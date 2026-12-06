use ktory_core::{Diagnostic, TagDeclarations, lint, parse};
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    fmt::Write as _,
    fs,
    path::{Path, PathBuf},
};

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
    Pending,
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
    pub pending: usize,
    pub checked_steps: usize,
}

impl Counts {
    fn add(&mut self, case: &CaseResult) {
        match case.status {
            Status::Pass => self.pass += 1,
            Status::Fail => self.fail += 1,
            Status::Pending => self.pending += 1,
        }
        self.checked_steps += case.checked_steps;
    }
}

#[derive(Debug)]
pub struct Report {
    pub cases: Vec<CaseResult>,
}

impl Report {
    pub fn success(&self) -> bool {
        !self.cases.is_empty()
            && self.cases.iter().all(|case| {
                case.status != Status::Fail
                    && (!(case.path.starts_with("diagnostics/") || case.path.starts_with("tags/"))
                        || case.status == Status::Pass)
            })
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
            if full || case.status == Status::Fail {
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
            "\n{:<18} {:>6} {:>6} {:>8} {:>13}",
            "folder", "pass", "fail", "pending", "steps checked"
        );
        for (name, counts) in folders.into_iter().chain([("TOTAL", total)]) {
            println!(
                "{:<18} {:>6} {:>6} {:>8} {:>13}",
                name, counts.pass, counts.fail, counts.pending, counts.checked_steps
            );
        }
    }
}

fn replay_case(root: &Path, fixture: &Value, checked: &mut usize) -> Result<Status, String> {
    if fixture["version"] != json!(1) {
        return Err("Expected version 1.".into());
    }
    let steps = fixture["steps"]
        .as_array()
        .filter(|steps| !steps.is_empty())
        .ok_or("Expected nonempty steps.")?;
    for (index, step) in steps.iter().enumerate() {
        let op = step["op"].as_str().ok_or("Missing operation.")?;
        let expectation = step
            .get("expect")
            .filter(|e| e.is_object())
            .ok_or("Missing expect.")?;
        let actual = match op {
            "lint" => {
                *checked += 1;
                // A successful load/start is unported and ends replay, so no
                // currently loaded source exists. Failed loads leave it unchanged.
                let source = if step.get("script").is_some() || step.get("scriptFile").is_some() {
                    step
                } else {
                    fixture
                };
                let source = read_source(root, source)?;
                let declared = match &fixture["tagDeclarations"] {
                    Value::Object(_) => Some(TagDeclarations::parse(&canonical_json(
                        &fixture["tagDeclarations"],
                    ))),
                    Value::String(file) => Some(TagDeclarations::parse(&read_repo_file(
                        root, file, ".json",
                    )?)),
                    Value::Null => None,
                    _ => return Err("tagDeclarations must be an object or a path.".into()),
                };
                let tags = declared.as_ref().and_then(|d| d.declarations.as_ref());
                json!({"error":null,"result":{
                    "diagnostics": diagnostics(&lint(&source, tags), true),
                    "declarationDiagnostics": diagnostics(declared.as_ref().map_or(&[], |d| d.errors.as_slice()), true),
                },"turn":null,"presentation":null,"state":null})
            }
            "start" | "loadScript"
                if expectation["error"]["category"] == "syntax"
                    && expectation.get("state") == Some(&Value::Null) =>
            {
                *checked += 1;
                let source = read_source(root, if op == "loadScript" { step } else { fixture })?;
                let error = match parse(&source) {
                    Ok(_) => {
                        return Err(format!(
                            "step {} ({op}): $.expect.error: expected {}, got null (parse succeeded)",
                            index + 1,
                            expectation["error"]
                        ));
                    }
                    Err(error) => error,
                };
                json!({"error":{"category":"syntax","lineNumber":(error.line > 0).then_some(error.line),
                    "columnNumber":(error.column > 0).then_some(error.column),"argument":null,"snapshotPath":null},
                    "result":null,"turn":null,"presentation":null,"state":null})
            }
            _ => return Ok(Status::Pending),
        };
        if step["throws"] != actual["error"]["category"] {
            return Err(format!(
                "step {} ({op}): $.expect.error.category: throws expected {}, got {}",
                index + 1,
                step["throws"],
                actual["error"]["category"]
            ));
        }
        if let Some(diff) = compare(expectation, &actual, "$.expect", &mut 0) {
            return Err(format!("step {} ({op}): {diff}", index + 1));
        }
    }
    Ok(Status::Pass)
}

pub fn run(root: &Path) -> Result<Report, String> {
    let mut cases = Vec::new();
    for path in case_paths(root)? {
        let mut checked_steps = 0;
        let (status, detail) = match read_case(root, &path)
            .and_then(|fixture| replay_case(root, &fixture, &mut checked_steps))
        {
            Ok(status) => (status, None),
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
        assert!(report.success(), "conformance milestone gate failed");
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
