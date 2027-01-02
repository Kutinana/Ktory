use std::cmp::Ordering;
use std::collections::HashSet;

use crate::ast::{builtin_tag, eq_ci, Script, StepId, Tag, TagId, TagValue};
use crate::dotnet::{cmp_ci, simple_upper};
use crate::json::{self, Json, LocatedData, LocatedValue, Position, Property};
use crate::{Diagnostic, Severity};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ParameterType {
    Any,
    String,
    Number,
    Boolean,
    Parameterized,
}

impl ParameterType {
    fn name(self) -> &'static str {
        match self {
            Self::Any => "Any",
            Self::String => "String",
            Self::Number => "Number",
            Self::Boolean => "Boolean",
            Self::Parameterized => "Parameterized",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagParameter {
    pub name: String,
    pub parameter_type: ParameterType,
    pub required: bool,
    pub positional: bool,
    pub summary: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagDeclaration {
    pub name: String,
    // Insertion order is observable in diagnostics; the positional parameters
    // are always the leading contiguous slice of this list.
    pub parameters: Vec<TagParameter>,
    pub open_args: bool,
    pub summary: Option<String>,
}

impl TagDeclaration {
    pub fn positional_parameters(&self) -> &[TagParameter] {
        let count = self.parameters.iter().take_while(|p| p.positional).count();
        &self.parameters[..count]
    }

    pub fn parameter(&self, name: &str) -> Option<&TagParameter> {
        self.parameters.iter().find(|p| eq_ci(&p.name, name))
    }

    #[cfg(feature = "project-lint")]
    fn definitions_match(&self, other: &Self) -> bool {
        self.open_args == other.open_args
            && self.summary == other.summary
            && self.positional_parameters().len() == other.positional_parameters().len()
            && self
                .positional_parameters()
                .iter()
                .zip(other.positional_parameters())
                .all(|(a, b)| eq_ci(&a.name, &b.name))
            && self.parameters.len() == other.parameters.len()
            && self.parameters.iter().all(|p| {
                other.parameter(&p.name).is_some_and(|q| {
                    p.parameter_type == q.parameter_type
                        && p.required == q.required
                        && p.positional == q.positional
                        && p.summary == q.summary
                })
            })
    }

    fn dump_json(&self, path: &str) -> Json {
        let parameters = sorted_by_name(&self.parameters, |p| &p.name);
        let positional = self
            .positional_parameters()
            .iter()
            .map(|p| {
                let index = parameters
                    .iter()
                    .position(|q| q.name == p.name)
                    .expect("parameter index");
                Json::from(format!("{path}.parameters[{index}][1]"))
            })
            .collect();
        Json::object([
            ("name", self.name.as_str().into()),
            ("openArgs", self.open_args.into()),
            (
                "parameters",
                Json::Array(
                    parameters
                        .iter()
                        .map(|p| Json::Array(vec![p.name.as_str().into(), p.dump_json()]))
                        .collect(),
                ),
            ),
            ("positionalParameters", Json::Array(positional)),
            ("summary", optional_string(self.summary.as_deref())),
        ])
    }
}

impl TagParameter {
    fn dump_json(&self) -> Json {
        Json::object([
            ("name", self.name.as_str().into()),
            ("positional", self.positional.into()),
            ("required", self.required.into()),
            ("summary", optional_string(self.summary.as_deref())),
            ("type", self.parameter_type.name().into()),
        ])
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagDeclarations {
    pub tags: Vec<TagDeclaration>,
}

#[derive(Clone, Debug)]
pub struct TagDeclarationParseResult {
    pub declarations: Option<TagDeclarations>,
    pub errors: Vec<Diagnostic>,
}

#[cfg(feature = "project-lint")]
#[derive(Clone, Debug)]
pub struct FileDiagnostic {
    pub path: String,
    pub diagnostic: Diagnostic,
}

#[cfg(feature = "project-lint")]
#[derive(Clone, Debug)]
pub struct MergeResult {
    pub declarations: Option<TagDeclarations>,
    pub diagnostics: Vec<FileDiagnostic>,
}

impl TagDeclarations {
    pub const FILE_NAME: &'static str = "ktory.tags.json";

    pub fn tag(&self, name: &str) -> Option<&TagDeclaration> {
        self.tags.iter().find(|tag| eq_ci(&tag.name, name))
    }

    pub fn parse(json: &str) -> TagDeclarationParseResult {
        let mut parser = DeclarationParser { errors: Vec::new() };
        let declarations = match json::read(json) {
            Ok(root) => {
                let tags = parser.read_declarations(&root);
                parser.errors.is_empty().then_some(TagDeclarations { tags })
            }
            Err(error) => {
                parser
                    .errors
                    .push(error_at(error.position, "KTR_D001", error.message));
                None
            }
        };
        TagDeclarationParseResult {
            declarations,
            errors: parser.errors,
        }
    }

    #[cfg(feature = "project-lint")]
    pub fn merge(files: &[(String, String)]) -> MergeResult {
        // C# deliberately sorts file paths by StringComparer.Ordinal rather than
        // the IReadOnlyDictionary's iteration order.
        let mut files = files.iter().collect::<Vec<_>>();
        files.sort_by(|a, b| ordinal_cmp(&a.0, &b.0));
        let mut diagnostics = Vec::new();
        if files.len() > 1 {
            let listed_paths = files
                .iter()
                .map(|f| format!("'{}'", f.0))
                .collect::<Vec<_>>()
                .join(", ");
            diagnostics.push(FileDiagnostic {
                path: files[0].0.clone(),
                diagnostic: Diagnostic::new(Severity::Warning, "KTR_D003", format!("Multiple project tag declaration files were found: {listed_paths}. Consider merging them into one {}.", Self::FILE_NAME), 1, 1),
            });
        }

        let mut tags: Vec<(TagDeclaration, &str, bool)> = Vec::new();
        let mut has_valid_file = false;
        for (path, text) in files {
            let parsed = Self::parse(text);
            diagnostics.extend(parsed.errors.into_iter().map(|diagnostic| FileDiagnostic {
                path: path.clone(),
                diagnostic,
            }));
            if let Some(declarations) = parsed.declarations {
                has_valid_file = true;
                for tag in declarations.tags {
                    if let Some((first, first_path, conflict)) = tags
                        .iter_mut()
                        .find(|(first, _, _)| eq_ci(&first.name, &tag.name))
                    {
                        if first.definitions_match(&tag) || *conflict {
                            continue;
                        }
                        *conflict = true;
                        diagnostics.push(FileDiagnostic {
                            path: path.clone(),
                            diagnostic: Diagnostic::new(Severity::Warning, "KTR_D004", format!("Conflicting definitions for tag '.{}' in '{}' and '{}'. Argument checks for this tag are skipped.", tag.name, first_path, path), 1, 1),
                        });
                    } else {
                        tags.push((tag, path, false));
                    }
                }
            }
        }
        let declarations = has_valid_file.then(|| Self {
            tags: tags
                .into_iter()
                .map(|(tag, _, conflict)| {
                    if conflict {
                        TagDeclaration {
                            name: tag.name,
                            parameters: Vec::new(),
                            open_args: true,
                            summary: None,
                        }
                    } else {
                        tag
                    }
                })
                .collect(),
        });
        MergeResult {
            declarations,
            diagnostics,
        }
    }

    pub fn dump(&self) -> Json {
        self.dump_at("$")
    }

    fn dump_at(&self, path: &str) -> Json {
        let tags = sorted_by_name(&self.tags, |t| &t.name);
        Json::object([(
            "tags",
            Json::Array(
                tags.iter()
                    .enumerate()
                    .map(|(i, tag)| {
                        Json::Array(vec![
                            tag.name.as_str().into(),
                            tag.dump_json(&format!("{path}.tags[{i}][1]")),
                        ])
                    })
                    .collect(),
            ),
        )])
    }
}

impl TagDeclarationParseResult {
    pub fn dump_json(&self) -> Json {
        Json::object([
            (
                "declarations",
                self.declarations
                    .as_ref()
                    .map_or(Json::Null, |d| d.dump_at("$.declarations")),
            ),
            (
                "errors",
                Json::Array(self.errors.iter().map(Diagnostic::dump).collect()),
            ),
        ])
    }
}

#[cfg(feature = "project-lint")]
impl MergeResult {
    pub fn dump_json(&self) -> Json {
        Json::object([
            (
                "declarations",
                self.declarations
                    .as_ref()
                    .map_or(Json::Null, |d| d.dump_at("$.declarations")),
            ),
            (
                "diagnostics",
                Json::Array(
                    self.diagnostics
                        .iter()
                        .map(FileDiagnostic::dump_json)
                        .collect(),
                ),
            ),
        ])
    }
}

#[cfg(feature = "project-lint")]
impl FileDiagnostic {
    pub fn dump_json(&self) -> Json {
        Json::object([
            ("path", self.path.as_str().into()),
            ("diagnostic", self.diagnostic.dump()),
        ])
    }
}

fn sorted_by_name<T>(values: &[T], name: impl Fn(&T) -> &str) -> Vec<&T> {
    let mut result = values.iter().collect::<Vec<_>>();
    result.sort_by(|a, b| ordinal_cmp(name(a), name(b)));
    result
}

fn ordinal_cmp(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

fn optional_string(value: Option<&str>) -> Json {
    value.map_or(Json::Null, Json::from)
}

fn error_at(position: Position, code: &str, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(
        Severity::Error,
        code,
        message,
        position.line,
        position.column,
    )
    .with_end(position.line, position.column + 1)
}

struct DeclarationParser {
    errors: Vec<Diagnostic>,
}

type Fields<'a> = Vec<(&'a str, &'a LocatedValue)>;

fn get<'a>(fields: &Fields<'a>, name: &str) -> Option<&'a LocatedValue> {
    fields
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| *value)
}

impl DeclarationParser {
    fn report(&mut self, position: Position, message: impl Into<String>) {
        self.errors.push(error_at(position, "KTR_D002", message));
    }

    fn read_declarations(&mut self, root: &LocatedValue) -> Vec<TagDeclaration> {
        let mut declarations = Vec::new();
        let Some(fields) = self.read_fields(root, "the declaration", &["tags"]) else {
            return declarations;
        };
        let Some(tags) = get(&fields, "tags") else {
            self.report(root.position, "Add a 'tags' object to the declaration.");
            return declarations;
        };
        let Some(entries) = self.read_object(tags, "'tags'") else {
            return declarations;
        };

        let mut names = Vec::new();
        for entry in entries {
            let previous_errors = self.errors.len();
            if entry.name.trim().is_empty() {
                self.report(entry.position, "Provide a non-empty tag name.");
            } else if builtin_tag(&entry.name) {
                self.report(
                    entry.position,
                    format!(
                        "'{}' is a reserved Ktory tag. Choose a different name.",
                        entry.name
                    ),
                );
            }
            if !add_name(&mut names, &entry.name) {
                self.report(entry.position, format!("Tag '{}' is declared more than once. Keep one declaration or rename the tag.", entry.name));
            }
            let Some(fields) = self.read_fields(
                &entry.value,
                &format!("tag '{}'", entry.name),
                &["summary", "params", "openArgs"],
            ) else {
                continue;
            };
            let summary = self.read_string(&fields, "summary");
            let open_args = self.read_boolean(&fields, "openArgs");
            let parameters =
                get(&fields, "params").map_or_else(Vec::new, |list| self.read_parameters(list));
            if self.errors.len() == previous_errors {
                declarations.push(TagDeclaration {
                    name: entry.name.clone(),
                    parameters,
                    open_args,
                    summary,
                });
            }
        }
        declarations
    }

    fn read_parameters(&mut self, value: &LocatedValue) -> Vec<TagParameter> {
        let mut parameters = Vec::new();
        let LocatedData::Array(entries) = &value.data else {
            self.report(value.position, "Write 'params' as a JSON array.");
            return parameters;
        };
        let mut names = Vec::new();
        let mut seen_named_only = false;
        for entry in entries {
            let Some(fields) = self.read_fields(
                entry,
                "a parameter",
                &["name", "type", "required", "positional", "summary"],
            ) else {
                continue;
            };
            let name_value = get(&fields, "name");
            let position = name_value.map_or(entry.position, |v| v.position);
            let name = name_value.and_then(|v| match &v.data {
                LocatedData::String(name, ..) => Some(name.as_str()),
                _ => None,
            });
            let parameter_type = self.read_type(&fields);
            let required = self.read_boolean(&fields, "required");
            let positional = self.read_boolean(&fields, "positional");
            let summary = self.read_string(&fields, "summary");
            if let Some(name) = name.filter(|name| !name.trim().is_empty()) {
                if !add_name(&mut names, name) {
                    self.report(position, format!("Parameter '{name}' is declared more than once. Keep one declaration or rename the parameter."));
                }
                if positional && seen_named_only {
                    self.report(
                        position,
                        format!(
                            "Move positional parameter '{name}' before all named-only parameters."
                        ),
                    );
                }
                parameters.push(TagParameter {
                    name: name.to_string(),
                    parameter_type,
                    required,
                    positional,
                    summary,
                });
            } else {
                self.report(
                    position,
                    "Provide a non-empty JSON string for the parameter's 'name'.",
                );
            }
            seen_named_only |= !positional;
        }
        parameters
    }

    fn read_type(&mut self, fields: &Fields<'_>) -> ParameterType {
        let Some(value) = get(fields, "type") else {
            return ParameterType::Any;
        };
        if let LocatedData::String(text, ..) = &value.data {
            match text.as_str() {
                "any" => return ParameterType::Any,
                "string" => return ParameterType::String,
                "number" => return ParameterType::Number,
                "boolean" => return ParameterType::Boolean,
                "parameterized" => return ParameterType::Parameterized,
                _ => {}
            }
        }
        self.report(
            value.position,
            "Use 'string', 'number', 'boolean', 'parameterized', or 'any' for a parameter type.",
        );
        ParameterType::Any
    }

    fn read_fields<'a>(
        &mut self,
        value: &'a LocatedValue,
        context: &str,
        allowed: &[&str],
    ) -> Option<Fields<'a>> {
        let entries = self.read_object(value, context)?;
        let mut fields = Vec::new();
        for entry in entries {
            if !allowed.contains(&entry.name.as_str()) {
                self.report(
                    entry.position,
                    format!(
                        "Unknown property '{}' in {context}. Use {}.",
                        entry.name,
                        allowed.join(", ")
                    ),
                );
            } else if get(&fields, &entry.name).is_some() {
                self.report(
                    entry.position,
                    format!(
                        "Property '{}' is repeated in {context}. Keep one value.",
                        entry.name
                    ),
                );
            } else {
                fields.push((entry.name.as_str(), &entry.value));
            }
        }
        Some(fields)
    }

    fn read_object<'a>(
        &mut self,
        value: &'a LocatedValue,
        context: &str,
    ) -> Option<&'a [Property]> {
        if let LocatedData::Object(entries) = &value.data {
            Some(entries)
        } else {
            self.report(value.position, format!("Use a JSON object for {context}."));
            None
        }
    }

    fn read_string(&mut self, fields: &Fields<'_>, name: &str) -> Option<String> {
        let value = get(fields, name)?;
        if let LocatedData::String(text, ..) = &value.data {
            return Some(text.clone());
        }
        self.report(value.position, format!("Write '{name}' as a JSON string."));
        None
    }

    fn read_boolean(&mut self, fields: &Fields<'_>, name: &str) -> bool {
        let Some(value) = get(fields, name) else {
            return false;
        };
        if let LocatedData::Bool(flag) = &value.data {
            return *flag;
        }
        self.report(value.position, format!("Use true or false for '{name}'."));
        false
    }
}

fn add_name<'a>(names: &mut Vec<&'a str>, name: &'a str) -> bool {
    if names.iter().any(|prev| eq_ci(prev, name)) {
        false
    } else {
        names.push(name);
        true
    }
}

pub(crate) fn check_tags(
    file: &Script,
    declarations: &TagDeclarations,
    diagnostics: &mut Vec<Diagnostic>,
) {
    let mut checker = DeclarationLinter {
        file,
        declarations,
        diagnostics,
        seen: HashSet::new(),
    };
    for speaker in &file.speakers {
        checker.check_tags(&speaker.default_tags);
    }
    for block in &file.blocks {
        checker.check_steps(&block.steps);
    }
}

struct DeclarationLinter<'a> {
    file: &'a Script,
    declarations: &'a TagDeclarations,
    diagnostics: &'a mut Vec<Diagnostic>,
    seen: HashSet<(u32, u32)>,
}

impl DeclarationLinter<'_> {
    fn check_tags(&mut self, tags: &[TagId]) {
        for id in tags {
            let tag = &self.file[*id];
            let (line, column, _, _) = tag.source_range;
            if builtin_tag(&tag.name) || !self.seen.insert((line, column)) {
                continue;
            }
            match self.declarations.tag(&tag.name) {
                None => {
                    let mut message = format!("Tag '.{}' is not declared.", tag.name);
                    if let Some(suggestion) = suggest_name(&tag.name, &self.declarations.tags) {
                        message.push_str(&format!(" Did you mean '.{suggestion}'?"));
                    }
                    warn(self.diagnostics, tag, "KTR_W007", message);
                }
                Some(declaration) if !declaration.open_args => {
                    check_arguments(tag, declaration, self.diagnostics)
                }
                _ => {}
            }
        }
    }

    fn check_steps(&mut self, steps: &[StepId]) {
        for id in steps {
            let step = &self.file[*id];
            self.check_tags(&step.tags);
            for item_id in step.container_items() {
                let item = &self.file[*item_id];
                self.check_tags(&item.tags);
                self.check_steps(&item.inline_steps);
            }
            self.check_steps(step.container_conditions());
            for branch in step.conditional_branches() {
                self.check_tags(&branch.tags);
                self.check_steps(&branch.steps);
            }
        }
    }
}

fn check_arguments(tag: &Tag, declaration: &TagDeclaration, diagnostics: &mut Vec<Diagnostic>) {
    let mut checker = ArgumentLinter {
        tag,
        diagnostics,
        supplied: Vec::new(),
        duplicates: Vec::new(),
    };
    let positional = declaration.positional_parameters();
    if tag.positional_args.len() > positional.len() {
        let message = match positional.len() {
            0 => "does not accept positional arguments".to_owned(),
            1 => "accepts at most one positional argument".to_owned(),
            limit => format!("accepts at most {limit} positional arguments"),
        };
        warn(
            checker.diagnostics,
            tag,
            "KTR_W009",
            format!(".{} {message}.", tag.name),
        );
    }

    for (parameter, value) in positional.iter().zip(&tag.positional_args) {
        checker.check_value(parameter, value);
    }
    for name in &tag.duplicate_named_args {
        checker.report_duplicate(name);
    }

    for (name, value) in &tag.named_args {
        if let Some(parameter) = declaration.parameter(name) {
            checker.check_value(parameter, value);
        } else {
            warn(
                checker.diagnostics,
                tag,
                "KTR_W008",
                format!(".{} does not accept argument '{name}'.", tag.name),
            );
        }
    }

    for parameter in &declaration.parameters {
        if parameter.required
            && !checker
                .supplied
                .iter()
                .any(|name| eq_ci(name, &parameter.name))
        {
            warn(
                checker.diagnostics,
                tag,
                "KTR_W010",
                format!(".{} requires '{}'.", tag.name, parameter.name),
            );
        }
    }
}

struct ArgumentLinter<'a> {
    tag: &'a Tag,
    diagnostics: &'a mut Vec<Diagnostic>,
    supplied: Vec<&'a str>,
    duplicates: Vec<&'a str>,
}

impl<'a> ArgumentLinter<'a> {
    fn report_duplicate(&mut self, name: &'a str) {
        if add_name(&mut self.duplicates, name) {
            warn(
                self.diagnostics,
                self.tag,
                "KTR_W012",
                format!(".{} repeats argument '{name}'.", self.tag.name),
            );
        }
    }

    fn check_value(&mut self, parameter: &'a TagParameter, value: &TagValue) {
        if !add_name(&mut self.supplied, &parameter.name) {
            self.report_duplicate(&parameter.name);
        }
        let matches = match parameter.parameter_type {
            ParameterType::Any => true,
            ParameterType::String => matches!(value, TagValue::String(_)),
            ParameterType::Number => matches!(value, TagValue::Integer(_) | TagValue::Number(_)),
            ParameterType::Boolean => matches!(value, TagValue::Bool(_)),
            ParameterType::Parameterized => matches!(value, TagValue::Parameterized(_)),
        };
        if !matches {
            let kind = parameter.parameter_type.name().to_ascii_lowercase();
            warn(
                self.diagnostics,
                self.tag,
                "KTR_W011",
                format!(
                    ".{} requires '{}' to be of type '{kind}'.",
                    self.tag.name, parameter.name
                ),
            );
        }
    }
}

fn warn(diagnostics: &mut Vec<Diagnostic>, tag: &Tag, code: &str, message: String) {
    let (line, column, end_line, end_column) = tag.source_range;
    diagnostics.push(
        Diagnostic::new(Severity::Warning, code, message, line, column)
            .with_end(end_line, end_column),
    );
}

fn suggest_name<'a>(name: &str, candidates: &'a [TagDeclaration]) -> Option<&'a str> {
    let name_utf16: Vec<u16> = name.encode_utf16().collect();
    let mut distance = if name_utf16.len() <= 4 { 1 } else { 2 };
    let mut best: Option<&str> = None;
    for candidate in candidates {
        let candidate_utf16: Vec<u16> = candidate.name.encode_utf16().collect();
        if name_utf16.len().abs_diff(candidate_utf16.len()) > distance {
            continue;
        }
        let current = edit_distance(&name_utf16, &candidate_utf16, distance);
        if current < distance
            || (current == distance
                && best.is_none_or(|b| cmp_ci(&candidate.name, b) == Ordering::Less))
        {
            distance = current;
            best = Some(candidate.name.as_str());
        }
    }
    best
}

fn edit_distance(left: &[u16], right: &[u16], limit: usize) -> usize {
    let mut row = (0..=right.len()).collect::<Vec<_>>();
    for (i, left) in left.iter().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        let mut minimum = row[0];
        for (j, right) in right.iter().enumerate() {
            let substitution = diagonal + usize::from(upper_unit(*left) != upper_unit(*right));
            diagonal = row[j + 1];
            row[j + 1] = substitution.min(1 + row[j].min(diagonal));
            minimum = minimum.min(row[j + 1]);
        }
        if minimum > limit {
            return limit + 1;
        }
    }
    row[right.len()]
}

fn upper_unit(unit: u16) -> u16 {
    char::from_u32(u32::from(unit)).map_or(unit, |c| simple_upper(c) as u16)
}

#[cfg(feature = "project-lint")]
pub fn builtin_tag_declarations() -> Vec<TagDeclaration> {
    let param = |name: &str,
                 parameter_type: ParameterType,
                 required: bool,
                 positional: bool,
                 summary: &str| TagParameter {
        name: name.to_owned(),
        parameter_type,
        required,
        positional,
        summary: Some(summary.to_owned()),
    };
    let tag = |name: &str, summary: &str, parameters: Vec<TagParameter>| TagDeclaration {
        name: name.to_owned(),
        parameters,
        open_args: false,
        summary: Some(summary.to_owned()),
    };
    vec![
        tag(
            "wait",
            "Pause presentation before continuing.",
            vec![param(
                "seconds",
                ParameterType::Number,
                false,
                true,
                "Duration in seconds to wait.",
            )],
        ),
        tag(
            "next",
            "Automatically advance to the next beat after an optional delay.",
            vec![param(
                "seconds",
                ParameterType::Number,
                false,
                true,
                "Delay in seconds before advancing.",
            )],
        ),
        tag(
            "duration",
            "Set how long a beat remains visible.",
            vec![param(
                "seconds",
                ParameterType::Number,
                true,
                true,
                "Visible duration in seconds.",
            )],
        ),
        tag(
            "skippable",
            "Control whether the player can skip or fast-forward a beat.",
            vec![
                param(
                    "enabled",
                    ParameterType::Boolean,
                    false,
                    true,
                    "Whether skipping is allowed.",
                ),
                param(
                    "seconds",
                    ParameterType::Number,
                    false,
                    true,
                    "Lockout duration in seconds before skipping is allowed.",
                ),
            ],
        ),
        tag(
            "loop",
            "Repeat a #choice menu.",
            vec![param(
                "count",
                ParameterType::Number,
                false,
                true,
                "Maximum number of iterations.",
            )],
        ),
        tag(
            "at",
            "Gate a beat until a clock reaches the target position.",
            vec![
                param(
                    "value",
                    ParameterType::Number,
                    true,
                    true,
                    "Clock position in seconds.",
                ),
                param(
                    "clock",
                    ParameterType::String,
                    false,
                    false,
                    "Name of the clock to wait on.",
                ),
            ],
        ),
        tag(
            "clock",
            "Declare a timeline clock.",
            vec![
                param(
                    "name",
                    ParameterType::String,
                    false,
                    false,
                    "Unique clock name.",
                ),
                param(
                    "source",
                    ParameterType::String,
                    false,
                    false,
                    "External clock source name.",
                ),
            ],
        ),
        tag(
            "defaultClock",
            "Select the default clock for subsequent .at(...) tags.",
            vec![param(
                "name",
                ParameterType::String,
                true,
                true,
                "Name of the clock to select as default.",
            )],
        ),
        tag(
            "resetClock",
            "Reset a clock back to zero.",
            vec![param(
                "name",
                ParameterType::String,
                false,
                true,
                "Name of the clock to reset.",
            )],
        ),
        tag(
            "track",
            "Start a concurrent track from a section.",
            vec![
                param(
                    "source",
                    ParameterType::String,
                    true,
                    true,
                    "Target section or file#section to run on the track.",
                ),
                param(
                    "name",
                    ParameterType::String,
                    false,
                    false,
                    "Optional track name for later stop or await.",
                ),
            ],
        ),
        tag(
            "stopTrack",
            "Stop a running named track.",
            vec![param(
                "name",
                ParameterType::String,
                true,
                true,
                "Name of the track to stop.",
            )],
        ),
        tag(
            "awaitTrack",
            "Wait until a named track finishes.",
            vec![param(
                "name",
                ParameterType::String,
                true,
                true,
                "Name of the track to await.",
            )],
        ),
        tag(
            "await",
            "Wait for the immediately preceding .track(...) to finish.",
            vec![],
        ),
    ]
}

#[cfg(feature = "project-lint")]
impl TagDeclaration {
    pub fn editor_json(&self, builtin: bool) -> Json {
        let params = self
            .parameters
            .iter()
            .map(|p| {
                Json::object([
                    ("name", p.name.as_str().into()),
                    ("type", p.parameter_type.name().to_ascii_lowercase().into()),
                    ("required", p.required.into()),
                    ("positional", p.positional.into()),
                    ("summary", optional_string(p.summary.as_deref())),
                ])
            })
            .collect();
        Json::object([
            ("name", self.name.as_str().into()),
            ("builtin", builtin.into()),
            ("summary", optional_string(self.summary.as_deref())),
            ("openArgs", self.open_args.into()),
            ("params", Json::Array(params)),
        ])
    }
}

#[cfg(feature = "project-lint")]
impl TagDeclarations {
    pub fn editor_metadata_json(declarations: Option<&TagDeclarations>) -> Json {
        let builtins = builtin_tag_declarations()
            .into_iter()
            .map(|tag| tag.editor_json(true))
            .collect();
        let tags = declarations
            .map(|decls| {
                sorted_by_name(&decls.tags, |t| &t.name)
                    .into_iter()
                    .map(|tag| tag.editor_json(false))
                    .collect()
            })
            .unwrap_or_default();
        Json::object([
            ("builtins", Json::Array(builtins)),
            ("tags", Json::Array(tags)),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(feature = "project-lint")]
    fn builtin_metadata_covers_all_builtin_stage_tags() {
        let builtins = builtin_tag_declarations();
        assert_eq!(builtins.len(), 13);
        for tag in &builtins {
            assert!(
                builtin_tag(&tag.name),
                "missing from ast::builtin_tag: {}",
                tag.name
            );
            assert!(tag.summary.as_deref().is_some_and(|s| !s.is_empty()));
        }
        let parsed = TagDeclarations::parse(
            r#"{"tags":{"sfx":{"summary":"Play audio","params":[{"name":"clip","type":"string","required":true,"positional":true,"summary":"Clip path"}]}}}"#,
        )
        .declarations
        .unwrap();
        let json = TagDeclarations::editor_metadata_json(Some(&parsed));
        assert_eq!(
            json.get("builtins").and_then(Json::as_array).unwrap().len(),
            13
        );
        let tags = json.get("tags").and_then(Json::as_array).unwrap();
        assert_eq!(tags.len(), 1);
        assert_eq!(tags[0].get("name"), Some(&"sfx".into()));
        assert_eq!(tags[0].get("builtin"), Some(&false.into()));
    }

    #[test]
    fn duplicate_fields_and_tag_case_errors_keep_order() {
        let result = TagDeclarations::parse(
            r#"{"tags":{"abc":{"summary":"","summary":"second"},"ABC":{}}}"#,
        );
        assert!(result.declarations.is_none());
        assert_eq!(result.errors.len(), 2);
        assert_eq!(
            result.errors[0].message,
            "Property 'summary' is repeated in tag 'abc'. Keep one value."
        );
        assert_eq!(
            result.errors[1].message,
            "Tag 'ABC' is declared more than once. Keep one declaration or rename the tag."
        );
    }

    #[test]
    #[cfg(feature = "project-lint")]
    fn merge_sorts_path_and_disables_conflicting_tag_arguments() {
        let files = [
            (
                "z.json".into(),
                r#"{"tags":{"A":{"params":[{"name":"x"}]},"b":{}}}"#.into(),
            ),
            ("a.json".into(), r#"{"tags":{"a":{}}}"#.into()),
        ];
        let result = TagDeclarations::merge(&files);
        assert_eq!(result.diagnostics.len(), 2);
        assert_eq!(result.diagnostics[0].path, "a.json");
        assert_eq!(result.diagnostics[1].path, "z.json");
        let declarations = result.declarations.unwrap();
        assert!(declarations.tag("A").unwrap().open_args);
        assert!(!declarations.tag("B").unwrap().open_args);
    }
}
