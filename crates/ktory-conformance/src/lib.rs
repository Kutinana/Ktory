use ktory_core::{
    Diagnostic, Script, SyntaxError, TagDeclarations, dotnet, lint, parse,
    runtime::{
        DisplayLifetimeController, ExecutionStatus, MultiTrackPresentationController,
        OperationError, PresentationController, PresentationError, PresentationResult,
        PresentationToken, RuntimeError, RuntimeErrorKind, Sequencer, TurnResult,
        UnknownConditionMode,
    },
};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, btree_map::Entry},
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

mod runtime_format;

use runtime_format::Formatter;

/// Locate the repository independently of the caller's current directory.
pub fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn read_text(path: &Path) -> Result<String, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(text
        .strip_prefix('\u{feff}')
        .unwrap_or(&text)
        .replace("\r\n", "\n"))
}

pub fn read_repo_file(root: &Path, path: &str, extension: &str) -> Result<String, String> {
    if !(path.starts_with("samples/") || path.starts_with("tests/conformance/scripts/"))
        || path.split('/').any(|part| matches!(part, "" | "." | ".."))
        || path.contains('\\')
        || !path.ends_with(extension)
    {
        return Err(format!("Invalid conformance input path '{path}'."));
    }
    read_text(&root.join(path))
}

pub fn read_source(root: &Path, value: &Value) -> Result<String, String> {
    match (&value["script"], &value["scriptFile"]) {
        (Value::String(text), Value::Null) => Ok(text.clone()),
        (Value::Null, Value::String(path)) => read_repo_file(root, path, ".ktr"),
        _ => Err("Specify exactly one of script or scriptFile.".into()),
    }
}

/// C# StringComparer.Ordinal compares UTF-16 code units, not UTF-8 bytes.
pub fn ordinal_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

pub fn case_paths(root: &Path) -> Result<Vec<String>, String> {
    fn visit(base: &Path, dir: &Path, result: &mut Vec<String>) -> Result<(), String> {
        for entry in fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let entry = entry.map_err(|e| e.to_string())?;
            let path = entry.path();
            if entry.file_type().map_err(|e| e.to_string())?.is_dir() {
                visit(base, &path, result)?;
            } else if path.extension().is_some_and(|ext| ext == "json") {
                result.push(
                    path.strip_prefix(base)
                        .unwrap()
                        .to_string_lossy()
                        .replace('\\', "/"),
                );
            }
        }
        Ok(())
    }
    let base = root.join("tests/conformance/cases");
    let mut result = Vec::new();
    visit(&base, &base, &mut result)?;
    result.sort_by(|a, b| ordinal_cmp(a, b));
    Ok(result)
}

pub fn read_case(root: &Path, path: &str) -> Result<Value, String> {
    let text = read_text(&root.join("tests/conformance/cases").join(path))?;
    serde_json::from_str(&text).map_err(|e| format!("{path}: {e}"))
}

/// Compact ASCII JSON, matching ConformanceFormat.Canonicalize().ToJsonString():
/// ordinal property order and the default System.Text.Json encoder.
pub fn canonical_json(value: &Value) -> String {
    fn string(out: &mut String, text: &str) {
        out.push('"');
        for unit in text.encode_utf16() {
            match unit {
                0x08 => out.push_str("\\b"),
                0x09 => out.push_str("\\t"),
                0x0a => out.push_str("\\n"),
                0x0c => out.push_str("\\f"),
                0x0d => out.push_str("\\r"),
                0x5c => out.push_str("\\\\"),
                // Default JavaScriptEncoder escapes HTML-sensitive characters and
                // quotes even when they are within a JSON string.
                0x20..=0x7e if !matches!(unit, 0x22 | 0x26 | 0x27 | 0x2b | 0x3c | 0x3e | 0x60) => {
                    out.push(char::from_u32(u32::from(unit)).unwrap());
                }
                _ => write!(out, "\\u{unit:04X}").unwrap(),
            }
        }
        out.push('"');
    }
    fn visit(out: &mut String, value: &Value) {
        match value {
            Value::String(s) => string(out, s),
            Value::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i != 0 {
                        out.push(',');
                    }
                    visit(out, item);
                }
                out.push(']');
            }
            Value::Object(obj) => {
                let mut fields: Vec<_> = obj.iter().collect();
                fields.sort_by(|(a, _), (b, _)| ordinal_cmp(a, b));
                out.push('{');
                for (i, (key, value)) in fields.into_iter().enumerate() {
                    if i != 0 {
                        out.push(',');
                    }
                    string(out, key);
                    out.push(':');
                    visit(out, value);
                }
                out.push('}');
            }
            Value::Number(number) => {
                // C# preserves signed 64-bit integers and normalizes other
                // numeric literals to a binary64 round-trip value.
                if let Some(i) = number.as_i64() {
                    write!(out, "{i}").unwrap();
                } else if let Some(n) = number.as_f64() {
                    if n == 0.0 {
                        out.push('0');
                    } else {
                        // .NET uses the shortest round-trip representation,
                        // switching to exponential notation at these thresholds.
                        if n.abs() < 1e-4 || n.abs() >= 1e17 {
                            let s = format!("{n:e}");
                            let (mantissa, exponent) = s.split_once('e').unwrap();
                            let exponent: i32 = exponent.parse().unwrap();
                            write!(out, "{mantissa}E{exponent:+03}").unwrap();
                        } else {
                            write!(out, "{n}").unwrap();
                        }
                    }
                } else {
                    out.push_str(&number.to_string());
                }
            }
            _ => out.push_str(&value.to_string()),
        }
    }
    let mut output = String::new();
    visit(&mut output, value);
    output
}

/// Convert a numeric JSON token into a signed normalized decimal coefficient
/// and its power of ten. This keeps 1, 1.0 and 1e0 equal without rounding away
/// distinctions between integers larger than 2^53.
fn decimal(token: &str) -> Option<(bool, String, i64)> {
    let (negative, token) = token
        .strip_prefix('-')
        .map_or((false, token), |s| (true, s));
    let (mantissa, exp) = token.split_once(['e', 'E']).unwrap_or((token, "0"));
    let exp: i64 = exp.parse().ok()?;
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let mut exponent = exp.checked_sub(fraction.len() as i64)?;
    let mut coefficient = format!("{whole}{fraction}")
        .trim_start_matches('0')
        .to_owned();
    if coefficient.is_empty() {
        return Some((false, "0".into(), 0));
    }
    while coefficient.ends_with('0') {
        coefficient.pop();
        exponent = exponent.checked_add(1)?;
    }
    Some((negative, coefficient, exponent))
}

/// Count compared leaf fields and report the first difference in ordinal order.
pub fn compare(expected: &Value, actual: &Value, path: &str, fields: &mut usize) -> Option<String> {
    match (expected, actual) {
        (Value::Object(e), Value::Object(a)) => {
            let mut names: Vec<_> = e.keys().chain(a.keys()).collect();
            names.sort_by(|a, b| ordinal_cmp(a, b));
            names.dedup();
            for name in names {
                let child = format!("{path}.{name}");
                let Some(ev) = e.get(name) else {
                    return Some(format!("{child}: unexpected field {}", a[name]));
                };
                let Some(av) = a.get(name) else {
                    return Some(format!("{child}: missing field (expected {ev})"));
                };
                if let Some(difference) = compare(ev, av, &child, fields) {
                    return Some(difference);
                }
            }
            None
        }
        (Value::Array(e), Value::Array(a)) => {
            for (i, (e, a)) in e.iter().zip(a).enumerate() {
                if let Some(difference) = compare(e, a, &format!("{path}[{i}]"), fields) {
                    return Some(difference);
                }
            }
            if e.len() == a.len() {
                None
            } else {
                Some(format!(
                    "{path}.length: expected {}, got {}",
                    e.len(),
                    a.len()
                ))
            }
        }
        (Value::Number(e), Value::Number(a)) => {
            *fields += 1;
            let (e, a) = (e.to_string(), a.to_string());
            let equal = e == a || decimal(&e).is_some_and(|e| Some(e) == decimal(&a));
            (!equal).then(|| format!("{path}: expected {e}, got {a}"))
        }
        _ => {
            *fields += 1;
            (expected != actual).then(|| format!("{path}: expected {expected}, got {actual}"))
        }
    }
}

pub fn diagnostics(values: &[Diagnostic], semantic: bool) -> Value {
    Value::Array(
        values
            .iter()
            .map(|d| {
                let mut value: Value =
                    serde_json::from_str(&d.dump().stringify()).expect("core diagnostic JSON");
                if semantic {
                    value["severity"] = json!(match value["severity"].as_u64().unwrap() {
                        1 => "error",
                        2 => "warning",
                        3 => "information",
                        4 => "hint",
                        _ => unreachable!(),
                    });
                }
                value
            })
            .collect(),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Pass,
    Fail,
}

#[derive(Debug)]
pub struct CaseResult {
    pub path: String,
    pub status: Status,
    pub checked_steps: usize,
    pub detail: Option<String>,
}

#[derive(Debug, Default)]
pub struct Counts {
    pub pass: usize,
    pub fail: usize,
    pub checked_steps: usize,
}

impl Counts {
    fn add(&mut self, case: &CaseResult) {
        match case.status {
            Status::Pass => self.pass += 1,
            Status::Fail => self.fail += 1,
        }
        self.checked_steps += case.checked_steps;
    }
}

#[derive(Debug)]
pub struct Report {
    pub cases: Vec<CaseResult>,
}

fn is_runtime_operation(op: &str) -> bool {
    matches!(
        op,
        "start"
            | "loadScript"
            | "step"
            | "choice"
            | "break"
            | "setLanguage"
            | "setSecondaryLanguage"
            | "setLanguages"
            | "setSectionLanguages"
            | "clearSectionLanguages"
            | "setVariable"
            | "updateClocks"
            | "publishClockPosition"
            | "provideEvaluations"
            | "exportSnapshot"
            | "restoreSnapshot"
            | "invalidateSession"
            | "releaseOutput"
            | "setupPresentation"
            | "preparePresentation"
            | "update"
            | "notifyPrintingFinished"
            | "handleUserClick"
            | "requestAdvance"
            | "refreshPresentationLanguage"
            | "showDisplay"
            | "finishDisplayPrinting"
            | "updateDisplay"
            | "clearDisplay"
    )
}

impl Report {
    pub fn success(&self) -> bool {
        !self.cases.is_empty() && self.cases.iter().all(|case| case.status == Status::Pass)
    }

    pub fn print(&self, full: bool) {
        let mut folders = BTreeMap::<&str, Counts>::new();
        let mut total = Counts::default();
        for case in &self.cases {
            folders
                .entry(case.path.split('/').next().unwrap_or(""))
                .or_default()
                .add(case);
            total.add(case);
            if full || case.status != Status::Pass {
                println!(
                    "{:?} {} ({} steps checked){}",
                    case.status,
                    case.path,
                    case.checked_steps,
                    case.detail
                        .as_ref()
                        .map_or(String::new(), |detail| format!(": {detail}"))
                );
            }
        }
        println!(
            "\n{:<18} {:>6} {:>6} {:>13}",
            "folder", "pass", "fail", "steps checked"
        );
        for (name, counts) in folders.into_iter().chain([("TOTAL", total)]) {
            println!(
                "{:<18} {:>6} {:>6} {:>13}",
                name, counts.pass, counts.fail, counts.checked_steps
            );
        }
    }
}

fn optional_string<'a>(value: &'a Value, name: &str) -> Result<Option<&'a str>, String> {
    match &value[name] {
        Value::Null => Ok(None),
        Value::String(value) => Ok(Some(value)),
        _ => Err(format!("Expected a string for '{name}'.")),
    }
}

fn required_string<'a>(value: &'a Value, name: &str) -> Result<&'a str, String> {
    optional_string(value, name)?.ok_or_else(|| format!("Missing conformance input '{name}'."))
}

fn optional_integer(value: &Value, name: &str) -> Result<Option<i64>, String> {
    match &value[name] {
        Value::Null => Ok(None),
        value => value
            .as_i64()
            .map(Some)
            .ok_or_else(|| format!("Expected an integer for '{name}'.")),
    }
}

fn required_bool(value: &Value, name: &str) -> Result<bool, String> {
    value
        .as_bool()
        .ok_or_else(|| format!("Expected a boolean for '{name}'."))
}

fn optional_number(value: &Value, name: &str) -> Result<Option<f64>, String> {
    match value {
        Value::Null => Ok(None),
        // An overflowing JSON number decodes to infinity, which the runtime validates.
        Value::Number(number) => number
            .as_str()
            .parse::<f64>()
            .map(Some)
            .map_err(|_| format!("Expected a number for '{name}'.")),
        _ => Err(format!("Expected a number for '{name}'.")),
    }
}

type SourcePositions = Vec<(String, Option<f64>)>;

fn source_positions(step: &Value) -> Result<Option<SourcePositions>, String> {
    let positions = match &step["sourcePositions"] {
        Value::Null => return Ok(None),
        Value::Object(positions) => positions,
        _ => return Err("sourcePositions must be an object or null.".into()),
    };
    positions
        .iter()
        .map(|(name, position)| Ok((name.clone(), optional_number(position, name)?)))
        .collect::<Result<Vec<_>, _>>()
        .map(Some)
}

fn budget(config: &Value, name: &str, default: i32) -> Result<i32, String> {
    optional_integer(config, name)?.map_or(Ok(default), |number| {
        i32::try_from(number).map_err(|_| format!("'{name}' is outside the 32-bit integer range."))
    })
}

fn evaluation_answers(step: &Value) -> Result<Option<Vec<(i64, bool)>>, String> {
    let answers = match &step["answers"] {
        Value::Null => return Ok(None),
        Value::Object(answers) => answers,
        _ => return Err("answers must be an object or null.".into()),
    };
    let mut parsed = BTreeMap::new();
    for (key, value) in answers {
        let id = dotnet::parse_i64(key)
            .ok_or_else(|| format!("Invalid evaluation request ID '{key}'."))?;
        if parsed.insert(id, required_bool(value, key)?).is_some() {
            return Err(format!("Duplicate evaluation request ID '{key}'."));
        }
    }
    Ok(Some(parsed.into_iter().collect()))
}

enum ReplayError {
    Fixture(String),
    Syntax(SyntaxError),
    Runtime(Box<OperationError>),
    Presentation(Box<PresentationError>),
    SnapshotOperation(RuntimeError),
}

impl From<String> for ReplayError {
    fn from(error: String) -> Self {
        Self::Fixture(error)
    }
}

impl From<Box<OperationError>> for ReplayError {
    fn from(error: Box<OperationError>) -> Self {
        Self::Runtime(error)
    }
}

impl From<Box<PresentationError>> for ReplayError {
    fn from(error: Box<PresentationError>) -> Self {
        Self::Presentation(error)
    }
}

#[derive(Default)]
struct Controllers {
    single: Option<PresentationController>,
    multi: Option<MultiTrackPresentationController>,
    display: DisplayLifetimeController,
}

impl Controllers {
    fn new(config: &Value) -> Result<Self, String> {
        let mut controllers = Self::default();
        let limit = budget(config, "autoAdvanceBudget", 64)?;
        match optional_string(config, "presentation")? {
            None => {}
            Some("single") => {
                let mut single = PresentationController::default();
                single.auto_step_sequencer = optional_bool(config, "autoStep")?.unwrap_or(true);
                single.max_auto_advances_per_batch = limit;
                controllers.single = Some(single);
            }
            Some("multi") => {
                let mut multi = MultiTrackPresentationController::default();
                multi.max_advances_per_batch = limit;
                controllers.multi = Some(multi);
            }
            Some(mode) => return Err(format!("Unknown presentation mode '{mode}'.")),
        }
        Ok(controllers)
    }

    fn single(&mut self) -> Result<&mut PresentationController, String> {
        self.single
            .as_mut()
            .ok_or_else(|| "Operation requires single presentation mode.".into())
    }

    fn multi(&mut self) -> Result<&mut MultiTrackPresentationController, String> {
        self.multi
            .as_mut()
            .ok_or_else(|| "Operation requires multi presentation mode.".into())
    }

    fn policy(&self) -> Option<&PresentationController> {
        self.single
            .as_ref()
            .or_else(|| self.multi.as_ref()?.get_controller("root"))
    }
}

fn optional_bool(value: &Value, name: &str) -> Result<Option<bool>, String> {
    match &value[name] {
        Value::Null => Ok(None),
        value => required_bool(value, name).map(Some),
    }
}

#[derive(Default)]
struct Deliveries {
    turn: Option<TurnResult>,
    presentation: Option<PresentationResult>,
}

struct Replay<'a> {
    config: &'a Value,
    session: Option<Sequencer>,
    controllers: Controllers,
    // Distinguish tokens from separate sequencers created by loadScript.
    next_namespace: u64,
    tokens: BTreeMap<String, PresentationToken>,
    snapshots: BTreeMap<String, String>,
    format: Formatter,
}

impl<'a> Replay<'a> {
    fn new(config: &'a Value) -> Self {
        Self {
            config,
            session: None,
            controllers: Controllers::default(),
            next_namespace: 0,
            tokens: BTreeMap::new(),
            snapshots: BTreeMap::new(),
            format: Formatter::default(),
        }
    }

    fn install(&mut self, script: Script) -> Result<(), ReplayError> {
        let session = configure_session(script, self.config, self.next_namespace)?;
        self.controllers = Controllers::new(self.config)?;
        self.session = Some(session);
        self.next_namespace += 1;
        Ok(())
    }

    fn load_script(&mut self, root: &Path, source: &Value) -> Result<(), ReplayError> {
        let script = parse(&read_source(root, source)?).map_err(ReplayError::Syntax)?;
        self.install(script)
    }

    fn execute(&mut self, op: &str, step: &Value) -> Result<(Value, Deliveries), ReplayError> {
        let session = self.session.as_mut().expect("installed sequencer");
        match op {
            "exportSnapshot" => {
                let raw = session
                    .export_snapshot()
                    .map_err(ReplayError::SnapshotOperation)?;
                let name = required_string(step, "name")?;
                let Entry::Vacant(slot) = self.snapshots.entry(name.to_owned()) else {
                    return Err(format!("Duplicate snapshot '{name}'.").into());
                };
                let projected = runtime_format::snapshot(slot.insert(raw))?;
                Ok((json!({"snapshot": projected}), Deliveries::default()))
            }
            "restoreSnapshot" => {
                let raw = match optional_string(step, "snapshotJson")? {
                    Some(raw) => raw,
                    None => {
                        let name = required_string(step, "name")?;
                        self.snapshots
                            .get(name)
                            .ok_or_else(|| format!("Unknown snapshot '{name}'."))?
                    }
                };
                let restored = session
                    .restore_snapshot(raw)
                    .map_err(ReplayError::SnapshotOperation)?;
                Ok((
                    json!({"scriptChanged": restored.script_changed}),
                    Deliveries {
                        turn: Some(restored.turn),
                        presentation: None,
                    },
                ))
            }
            _ => {
                let deliveries = execute_runtime_step(
                    session,
                    &mut self.controllers,
                    self.config,
                    &self.tokens,
                    op,
                    step,
                )?;
                Ok((Value::Null, deliveries))
            }
        }
    }

    fn observe(
        &mut self,
        step: &Value,
        execution: Result<(Value, Deliveries), ReplayError>,
    ) -> Result<Value, String> {
        let session = self.session.as_ref();
        let (result, execution) = match execution {
            Ok((result, deliveries)) => (result, Ok(deliveries)),
            Err(error) => (Value::Null, Err(error)),
        };
        let (error, deliveries, argument) =
            observe_runtime(execution, session.filter(|_| step["op"] != "loadScript"))?;
        save_token(&mut self.tokens, session, step, &deliveries)?;
        Ok(self.format.normalize(json!({
            "error": error,
            "result": result,
            "turn": deliveries.turn.as_ref().zip(session)
                .map(|(turn, session)| runtime_format::turn(turn, argument.as_deref(), session)),
            "presentation": deliveries.presentation.as_ref().zip(session)
                .map(|(result, session)| runtime_format::presentation(result, session)),
            "state": session.map(|session| runtime_format::state(
                session, self.controllers.policy(),
                self.controllers.multi.as_ref().map(MultiTrackPresentationController::has_deferred_advance),
            )),
        })))
    }
}

fn lint_fixture(root: &Path, fixture: &Value, source: &Value) -> Result<Value, String> {
    let declared = match &fixture["tagDeclarations"] {
        inline @ Value::Object(_) => Some(TagDeclarations::parse(&canonical_json(inline))),
        Value::String(file) => Some(TagDeclarations::parse(&read_repo_file(
            root, file, ".json",
        )?)),
        Value::Null => None,
        _ => return Err("tagDeclarations must be an object or a path.".into()),
    };
    let tags = declared.as_ref().and_then(|d| d.declarations.as_ref());
    Ok(json!({
        "diagnostics": diagnostics(&lint(&read_source(root, source)?, tags), true),
        "declarationDiagnostics": diagnostics(declared.as_ref().map_or(&[], |d| d.errors.as_slice()), true),
    }))
}

fn configure_session(
    script: Script,
    config: &Value,
    namespace: u64,
) -> Result<Sequencer, ReplayError> {
    let mut session = Sequencer::with_session_namespace(script, namespace);
    session.condition_mode = match optional_string(config, "conditionMode")? {
        None | Some("askHost") => UnknownConditionMode::AskHost,
        Some("treatUnknownAsFalse") => UnknownConditionMode::TreatUnknownAsFalse,
        Some("treatUnknownAsTrue") => UnknownConditionMode::TreatUnknownAsTrue,
        Some(mode) => return Err(format!("Unknown conditionMode '{mode}'.").into()),
    };
    session.max_instruction_budget_per_advance = budget(config, "instructionBudget", 10000)?;
    session.max_instruction_budget_per_batch = budget(config, "batchBudget", 10000)?;
    session.max_active_lanes = budget(config, "playheadBudget", 128)?;
    match &config["variables"] {
        Value::Null => {}
        Value::Object(variables) => {
            let mut variables: Vec<_> = variables.iter().collect();
            variables.sort_by(|(a, _), (b, _)| ordinal_cmp(a, b));
            for (name, value) in variables {
                session.set_variable(name, required_bool(value, name)?)?;
            }
        }
        _ => return Err("config.variables must be an object.".to_owned().into()),
    }
    session.set_language_output(
        optional_string(config, "primaryLanguage")?,
        optional_string(config, "secondaryLanguage")?,
    )?;
    Ok(session)
}

fn execute_runtime_step(
    session: &mut Sequencer,
    controllers: &mut Controllers,
    config: &Value,
    tokens: &BTreeMap<String, PresentationToken>,
    op: &str,
    step: &Value,
) -> Result<Deliveries, ReplayError> {
    let token_name = optional_string(step, "token")?;
    let token = match token_name {
        None | Some("current") => session.current_presentation_token(),
        Some(name) => tokens
            .get(name)
            .cloned()
            .ok_or_else(|| format!("Unknown token '{name}'."))?,
    };
    let token_override = token_name.map(|_| &token);
    let primary = optional_string(step, "primaryLanguage")?;
    let secondary = optional_string(step, "secondaryLanguage")?;
    let presentation_id = || optional_integer(step, "presentationId");
    let value_or_config = |name| {
        optional_string(
            if step.get(name).is_some() {
                step
            } else {
                config
            },
            name,
        )
    };

    let turn = match op {
        "advance" => advance(session, walk_number(step, "r")?),
        "start" => session.start(
            value_or_config("entry")?,
            value_or_config("primaryLanguage")?,
            value_or_config("secondaryLanguage")?,
        ),
        "step" => match token_override {
            Some(token) => session.step_with_token(token),
            None => session.step(presentation_id()?),
        },
        "choice" => {
            let choice = if step.get("choiceIndex").is_some() {
                let index = walk_number(step, "choiceIndex")?;
                session
                    .current_choice()
                    .filter(|choice| !choice.options.is_empty())
                    .map(|choice| {
                        choice.options[(index % choice.options.len() as u64) as usize]
                            .id
                            .clone()
                    })
                    .unwrap_or_default()
            } else {
                required_string(step, "choice")?.to_owned()
            };
            match token_override {
                Some(token) => session.submit_choice_with_token(&choice, token),
                None => session.submit_choice(&choice, presentation_id()?),
            }
        }
        "break" => match token_override {
            Some(token) => session.break_loop_with_token(token),
            None => session.break_loop(presentation_id()?),
        },
        "setLanguage" => match token_override {
            Some(token) => session.set_language_with_token(primary, token),
            None => session.set_language(primary),
        },
        "setSecondaryLanguage" => match token_override {
            Some(token) => session.set_secondary_language_with_token(secondary, token),
            None => session.set_secondary_language(secondary),
        },
        "setLanguages" => match token_override {
            Some(token) => session.set_language_output_with_token(primary, secondary, token),
            None => session.set_language_output(primary, secondary),
        },
        "setSectionLanguages" => {
            let section = required_string(step, "section")?;
            let primary = primary
                .ok_or_else(|| "setSectionLanguages requires primaryLanguage.".to_owned())?;
            match token_override {
                Some(token) => session
                    .set_section_language_output_with_token(section, primary, secondary, token),
                None => session.set_section_language_output(section, primary, secondary),
            }
        }
        "clearSectionLanguages" => {
            let section = required_string(step, "section")?;
            match token_override {
                Some(token) => session.clear_section_language_output_with_token(section, token),
                None => session.clear_section_language_output(section),
            }
        }
        "setVariable" => session.set_variable(
            required_string(step, "name")?,
            required_bool(&step["value"], "value")?,
        ),
        "updateClocks" => session.update_clocks(
            optional_number(&step["delta"], "delta")?.unwrap_or_default(),
            source_positions(step)?.as_deref(),
            token.session_id(),
        ),
        "publishClockPosition" => session.publish_clock_position(
            required_string(step, "source")?,
            optional_number(&step["position"], "position")?
                .ok_or_else(|| "Missing conformance input 'position'.".to_owned())?,
            token.session_id(),
        ),
        "provideEvaluations" => {
            let answers = match optional_string(step, "answerCase")? {
                Some("extra") => {
                    let mut answers: Vec<_> = session
                        .get_pending_evaluations()
                        .iter()
                        .map(|request| (request.request_id, false))
                        .collect();
                    answers.push((0, false));
                    Some(answers)
                }
                Some("old") => {
                    let oldest = session
                        .get_pending_evaluations()
                        .iter()
                        .map(|request| request.request_id)
                        .min()
                        .unwrap_or(1);
                    Some(vec![(oldest - 1, false)])
                }
                Some(case) => return Err(format!("Unknown answerCase '{case}'.").into()),
                None => evaluation_answers(step)?,
            };
            session.provide_evaluations(token.session_id(), answers.as_deref())
        }
        "invalidateSession" => session.invalidate_session(),
        "releaseOutput" => session.release_output(&token),
        _ => {
            let presentation =
                execute_presentation_step(session, controllers, op, step, &token, token_override)?;
            return Ok(Deliveries {
                turn: None,
                presentation: Some(presentation),
            });
        }
    }?;
    Ok(Deliveries {
        turn: Some(turn),
        presentation: None,
    })
}

fn execute_presentation_step(
    session: &mut Sequencer,
    controllers: &mut Controllers,
    op: &str,
    step: &Value,
    token: &PresentationToken,
    token_override: Option<&PresentationToken>,
) -> Result<PresentationResult, ReplayError> {
    let delta = || optional_number(&step["delta"], "delta").map(Option::unwrap_or_default);
    let result = match op {
        "setupPresentation" => match &mut controllers.multi {
            Some(multi) => multi.synchronize(session),
            None => controllers.single()?.setup_for_current_beat(session),
        },
        "preparePresentation" => controllers.multi()?.prepare_current_presentation(session),
        "update" => match (&mut controllers.multi, token_override) {
            (Some(multi), Some(token)) => multi.update_presentation(session, delta()?, token),
            (Some(multi), None) => multi.update(session, delta()?),
            (None, Some(token)) => {
                controllers
                    .single()?
                    .update_with_token(session, delta()?, token)
            }
            (None, None) => controllers.single()?.update(session, delta()?),
        },
        "notifyPrintingFinished" => match &mut controllers.multi {
            Some(multi) => multi.notify_printing_finished(session, token),
            None => controllers
                .single()?
                .notify_printing_finished(session, token_override),
        },
        "handleUserClick" => match &mut controllers.multi {
            Some(multi) => multi.handle_user_click(session, token),
            None => controllers
                .single()?
                .handle_user_click(session, token_override),
        },
        "requestAdvance" => controllers
            .single()?
            .request_advance(session, token_override),
        "refreshPresentationLanguage" => {
            let secondary_only = optional_bool(step, "secondaryOnly")?.unwrap_or(false);
            let complete = optional_bool(step, "completePrinting")?.unwrap_or(true);
            return Ok(match &mut controllers.multi {
                Some(multi) => multi.refresh_language(session, secondary_only, complete),
                None if secondary_only => controllers.single()?.refresh_secondary_language(session),
                None => controllers.single()?.refresh_language(session, complete),
            });
        }
        "showDisplay" => {
            let payload = session
                .get_presentation(token)
                .and_then(|lane| lane.payload)
                .ok_or("showDisplay requires an active payload for the token.".to_owned())?;
            return Ok(controllers.display.show(session.script(), &payload, token));
        }
        "finishDisplayPrinting" => return Ok(controllers.display.notify_printing_finished(token)),
        "updateDisplay" => controllers.display.update(delta()?),
        "clearDisplay" => return Ok(controllers.display.clear()),
        _ => return Err(format!("Unknown conformance operation '{op}'.").into()),
    };
    Ok(result?)
}

fn walk_number(step: &Value, key: &str) -> Result<u64, String> {
    step[key]
        .as_u64()
        .ok_or_else(|| format!("Expected an unsigned integer for '{key}'."))
}

fn advance(session: &mut Sequencer, r: u64) -> ktory_core::runtime::OperationResult {
    // At a choice, submit selectable option r % count (step if none). At an evaluation,
    // answer requests in requestId order with bit i of r (zero beyond 64 bits).
    // At a clock or track wait, 7/8 of advances target the first gate by publishing its threshold
    // or advancing by the distance to it (rounded up if needed). Otherwise step.
    if session.status() == ExecutionStatus::AwaitingChoice
        && let Some(choice) = session.current_choice()
    {
        let options: Vec<_> = choice
            .options
            .iter()
            .filter(|option| option.can_select)
            .collect();
        if !options.is_empty() {
            let id = options[(r % options.len() as u64) as usize].id.clone();
            return session.submit_choice(&id, None);
        }
    }
    if session.status() == ExecutionStatus::WaitingForEvaluation {
        let session_id = session.current_session_id().to_owned();
        let mut requests: Vec<_> = session.get_pending_evaluations().iter().collect();
        requests.sort_unstable_by_key(|request| request.request_id);
        let mut answers = Vec::with_capacity(requests.len());
        for (i, request) in requests.iter().enumerate() {
            answers.push((request.request_id, i < 64 && (r >> i) & 1 != 0));
        }
        return session.provide_evaluations(&session_id, Some(&answers));
    }
    if matches!(
        session.status(),
        ExecutionStatus::WaitingForClock | ExecutionStatus::WaitingForTrack
    ) && !r.is_multiple_of(8)
        && let Some(gate) = session.get_pending_clock_gates().into_iter().next()
    {
        let session_id = session.current_session_id().to_owned();
        if let Some(source) = gate.source_name {
            return session.publish_clock_position(&source, gate.position, &session_id);
        }
        let current = gate.clock_position.unwrap_or(0.0);
        let mut delta = (gate.position - current).max(0.0);
        if current + delta < gate.position {
            delta = delta.next_up();
        }
        return session.update_clocks(delta, None, &session_id);
    }
    session.step(None)
}

fn save_token(
    tokens: &mut BTreeMap<String, PresentationToken>,
    session: Option<&Sequencer>,
    step: &Value,
    deliveries: &Deliveries,
) -> Result<(), String> {
    let Some(name) = optional_string(step, "saveToken")? else {
        return Ok(());
    };
    let token = match &step["tokenFrom"] {
        Value::Null => session
            .ok_or("No current session for saveToken.")?
            .current_presentation_token(),
        from @ Value::Object(_) => {
            if let Some(index) = optional_integer(from, "output")? {
                usize::try_from(index)
                    .ok()
                    .and_then(|index| deliveries.turn.as_ref()?.outputs.get(index))
                    .ok_or("No turn output at tokenFrom.output.")?
                    .token
                    .clone()
            } else if let Some(index) = optional_integer(from, "delivery")? {
                usize::try_from(index)
                    .ok()
                    .and_then(|index| deliveries.presentation.as_ref()?.deliveries.get(index))
                    .ok_or("No presentation delivery at tokenFrom.delivery.")?
                    .token
                    .clone()
            } else {
                return Err("Invalid tokenFrom.".into());
            }
        }
        _ => return Err("Invalid tokenFrom.".into()),
    };
    match tokens.entry(name.to_owned()) {
        Entry::Vacant(slot) => {
            slot.insert(token);
            Ok(())
        }
        Entry::Occupied(_) => Err(format!("Duplicate token '{name}'.")),
    }
}

fn error_value(
    category: &str,
    line: Option<u32>,
    column: Option<u32>,
    argument: Option<&str>,
) -> Value {
    json!({
        "category": category,
        "lineNumber": line.filter(|&line| line > 0),
        "columnNumber": column.filter(|&column| column > 0),
        "argument": argument,
        "snapshotPath": null,
    })
}

fn argument_name(name: Option<&str>) -> Option<&str> {
    match name {
        Some("deltaTime") => Some("delta"),
        Some("sourceName") => Some("source"),
        Some("primaryLocale") => Some("primaryLanguage"),
        _ => name,
    }
}

fn format_runtime_error(
    error: &RuntimeError,
    session: Option<&Sequencer>,
) -> (Value, Option<String>) {
    let category = match error.kind {
        RuntimeErrorKind::Execution if session.is_none() => "syntax",
        RuntimeErrorKind::Execution => "execution",
        RuntimeErrorKind::ControlFlow => "controlFlow",
        RuntimeErrorKind::InstructionBudget => "instructionBudget",
        RuntimeErrorKind::Argument => "argument",
        RuntimeErrorKind::Snapshot => return (format_snapshot_error(&error.message), None),
    };
    let line = error.line.filter(|&line| line > 0).or_else(|| {
        if matches!(category, "argument" | "syntax") {
            None
        } else {
            session.map(Sequencer::current_line_number)
        }
    });
    let argument = argument_name(error.argument.as_deref()).map(str::to_owned);
    (
        error_value(category, line, error.column, argument.as_deref()),
        argument,
    )
}

fn format_snapshot_error(message: &str) -> Value {
    let location = message
        .strip_prefix("Invalid session snapshot JSON at ")
        .and_then(|location| location.split_once(". "))
        .and_then(|(location, _)| location.split_once(':'))
        .and_then(|(line, column)| Some((line.parse().ok()?, column.parse().ok()?)));
    let mut error = error_value(
        "snapshot",
        location.map(|(line, _)| line),
        location.map(|(_, column)| column),
        None,
    );
    if let Some((path, reason)) = message
        .strip_prefix("Cannot restore session snapshot at ")
        .and_then(|rest| rest.split_once(". "))
        .filter(|(path, _)| {
            path.starts_with("snapshot")
                && path
                    .chars()
                    .all(|ch| dotnet::word(ch) || ".[]".contains(ch))
        })
    {
        let missing = reason
            .strip_prefix("missing field '")
            .and_then(|reason| reason.split_once('\''))
            .filter(|(field, _)| !field.is_empty());
        error["snapshotPath"] =
            json!(missing.map_or_else(|| path.to_owned(), |(field, _)| format!("{path}.{field}"),));
    }
    error
}

fn runtime_failure(
    error: RuntimeError,
    deliveries: Deliveries,
    session: Option<&Sequencer>,
) -> (Value, Deliveries, Option<String>) {
    let (error, argument) = format_runtime_error(&error, session);
    (error, deliveries, argument)
}

fn observe_runtime(
    result: Result<Deliveries, ReplayError>,
    session: Option<&Sequencer>,
) -> Result<(Value, Deliveries, Option<String>), String> {
    Ok(match result {
        Ok(deliveries) => (Value::Null, deliveries, None),
        Err(ReplayError::Syntax(error)) => (
            error_value("syntax", Some(error.line), Some(error.column), None),
            Deliveries::default(),
            None,
        ),
        Err(ReplayError::Runtime(failure)) => {
            let OperationError { error, turn } = *failure;
            runtime_failure(
                error,
                Deliveries {
                    turn: Some(turn),
                    presentation: None,
                },
                session,
            )
        }
        Err(ReplayError::Presentation(failure)) => {
            let PresentationError {
                error,
                turn,
                presentation,
            } = *failure;
            runtime_failure(error, Deliveries { turn, presentation }, session)
        }
        Err(ReplayError::SnapshotOperation(error)) => {
            runtime_failure(error, Deliveries::default(), session)
        }
        Err(ReplayError::Fixture(error)) => return Err(error),
    })
}

/// A single differential walk, with the same operation and identity formatting as conformance replay.
pub struct RuntimeWalk<'a> {
    replay: Replay<'a>,
    previous_state: Value,
    snapshot_error: Option<String>,
}

impl<'a> RuntimeWalk<'a> {
    pub fn new(script: Script, config: &'a Value) -> Result<Self, String> {
        let mut replay = Replay::new(config);
        replay.install(script).map_err(walk_setup_error)?;
        Ok(Self {
            replay,
            previous_state: Value::Null,
            snapshot_error: None,
        })
    }

    pub fn snapshot(&self, name: &str) -> Option<&str> {
        self.replay.snapshots.get(name).map(String::as_str)
    }

    pub fn snapshot_error(&self) -> Option<&str> {
        self.snapshot_error.as_deref()
    }

    pub fn run(&mut self, step: &Value) -> Result<Value, String> {
        let op = required_string(step, "op")?;
        // For showDisplay with no active Main payload, execute updateDisplay(0).
        let fallback;
        let (op, step) = if op == "showDisplay"
            && !self.replay.session.as_ref().is_some_and(|session| {
                session
                    .get_active_presentations()
                    .iter()
                    .any(|lane| lane.is_main && lane.payload.is_some())
            }) {
            fallback = json!({"op": "updateDisplay", "delta": 0});
            ("updateDisplay", &fallback)
        } else {
            (op, step)
        };
        let execution = if op == "loadScript" {
            self.replay
                .load_script(&repository_root(), step)
                .map(|()| (Value::Null, Deliveries::default()))
        } else {
            self.replay.execute(op, step)
        };
        self.snapshot_error = match &execution {
            Err(ReplayError::SnapshotOperation(error)) => Some(error.message.clone()),
            _ => None,
        };
        let mut actual = self.replay.observe(step, execution)?;
        // Repeat states are recoverable from the most recent full state in this walk.
        if actual["state"] == self.previous_state {
            actual["state"] = json!("unchanged");
        } else {
            self.previous_state = actual["state"].clone();
        }
        Ok(actual)
    }
}

fn walk_setup_error(error: ReplayError) -> String {
    match error {
        ReplayError::Fixture(error) => error,
        ReplayError::Syntax(error) => error.message,
        ReplayError::Runtime(error) => error.to_string(),
        ReplayError::Presentation(error) => error.to_string(),
        ReplayError::SnapshotOperation(error) => error.message,
    }
}

fn replay_case(root: &Path, fixture: &Value, checked: &mut usize) -> Result<(), String> {
    if fixture["version"] != json!(1) {
        return Err("Expected version 1.".into());
    }
    let steps = fixture["steps"]
        .as_array()
        .filter(|steps| !steps.is_empty())
        .ok_or("Expected nonempty steps.")?;
    let config = &fixture["config"];
    if !config.is_null() && !config.is_object() {
        return Err("config must be an object.".into());
    }
    let mut replay = Replay::new(config);
    let mut loaded_source = fixture;
    for (index, step) in steps.iter().enumerate() {
        let op = required_string(step, "op")?;
        let context = |message: &str| format!("step {} ({op}): {message}", index + 1);
        let expectation = step
            .get("expect")
            .filter(|e| e.is_object())
            .ok_or_else(|| context("Missing expect."))?;
        let execution = match op {
            "lint" => {
                let source = if step.get("script").is_some() || step.get("scriptFile").is_some() {
                    step
                } else {
                    loaded_source
                };
                lint_fixture(root, fixture, source)
                    .map(|result| (result, Deliveries::default()))
                    .map_err(ReplayError::Fixture)
            }
            "loadScript" => replay.load_script(root, step).map(|()| {
                loaded_source = step;
                (Value::Null, Deliveries::default())
            }),
            _ if is_runtime_operation(op) => {
                let setup = if replay.session.is_none() {
                    replay.load_script(root, fixture)
                } else {
                    Ok(())
                };
                setup.and_then(|()| replay.execute(op, step))
            }
            _ => return Err(context(&format!("Unknown conformance operation '{op}'."))),
        };
        let actual = replay
            .observe(step, execution)
            .map_err(|error| context(&error))?;
        let error = &actual["error"];
        *checked += 1;
        if step["throws"] != error["category"] {
            return Err(context(&format!(
                "$.expect.error.category: throws expected {}, got {}",
                step["throws"], error["category"]
            )));
        }
        if let Some(diff) = compare(expectation, &actual, "$.expect", &mut 0) {
            return Err(context(&diff));
        }
    }
    Ok(())
}

pub fn run(root: &Path) -> Result<Report, String> {
    let mut cases = Vec::new();
    for path in case_paths(root)? {
        let mut checked_steps = 0;
        let (status, detail) = match read_case(root, &path)
            .and_then(|fixture| replay_case(root, &fixture, &mut checked_steps))
        {
            Ok(()) => (Status::Pass, None),
            Err(error) => (Status::Fail, Some(error)),
        };
        cases.push(CaseResult {
            path,
            status,
            checked_steps,
            detail,
        });
    }
    Ok(Report { cases })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_corpus() {
        let report = run(&repository_root()).unwrap();
        report.print(false);
        assert!(report.success(), "conformance suite failed");
    }

    #[test]
    fn exact_numeric_comparison() {
        let parse_json = |s: &str| serde_json::from_str(s).unwrap();
        assert!(compare(&parse_json("1"), &parse_json("1.0e0"), "$", &mut 0).is_none());
        assert!(
            compare(
                &parse_json("9007199254740992"),
                &parse_json("9007199254740993"),
                "$",
                &mut 0
            )
            .is_some()
        );
        assert!(compare(&json!({"v":null}), &json!({}), "$", &mut 0).is_some());
        assert!(compare(&Value::Null, &json!([]), "$", &mut 0).is_some());
    }

    #[test]
    fn compact_ascii_utf16_order() {
        assert_eq!(
            canonical_json(&json!({"\u{e000}":1, "😀":"中文<&"})),
            r#"{"\uD83D\uDE00":"\u4E2D\u6587\u003C\u0026","\uE000":1}"#
        );
    }
}
