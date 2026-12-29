use crate::ast::{FlowType, Script, StepKind, SyntaxError};
use crate::dotnet::{ordinal_ignore_case_key, with_ordinal_ignore_case_key};
use crate::json::{self, Json};
use crate::{
    linter, Diagnostic, DiagnosticAction, DiagnosticCode, DiagnosticParams, ProjectContext,
    Severity,
};
use std::collections::{HashMap, HashSet};

mod reachability;

/// Parses and validates a script, returning its source structure and diagnostics.
/// An unterminated raw fence leaves only the source prefix the parser could analyze.
pub fn analyze(source: &str) -> Json {
    analyze_with_project(source, &ProjectContext::default(), true)
}

/// Parses and validates a script, streaming its source structure and diagnostics
/// directly to JSON without building intermediate DOM nodes for source details.
pub fn analyze_json(source: &str) -> String {
    analyze_with_project_json(source, &ProjectContext::default(), true)
}

/// Read-only analysis for editor clients. Compact replies carry diagnostics and
/// symbols, omitting the per-line projection and tag ranges used by the CLI.
pub fn analyze_with_project(source: &str, project: &ProjectContext, full: bool) -> Json {
    analyze_document(source, project, full).into_json()
}

/// Read-only analysis streamed directly to a JSON string.
pub fn analyze_with_project_json(source: &str, project: &ProjectContext, full: bool) -> String {
    analyze_document(source, project, full).to_json_string()
}

fn analyze_document(source: &str, project: &ProjectContext, full: bool) -> AnalysisOutput {
    let mut analysis = Analysis {
        full,
        ..Analysis::default()
    };
    let mut lint_recovery = super::LintRecovery::default();
    let mut errors = Vec::new();
    let mut lint_diagnostics = Vec::new();
    let mut editor_diagnostics = Vec::new();

    match super::parse_document::<true, true>(
        source,
        None,
        Some(&mut lint_recovery),
        Some(&mut analysis),
        Some(&mut errors),
        Some(project),
    ) {
        Ok((file, sections)) => {
            undeclared_speakers(&file, &errors, &mut editor_diagnostics);
            if errors
                .iter()
                .all(|error| error_severity(error) != Severity::Error)
            {
                lint_diagnostics = linter::lint_editor_document(&file);
                if project.is_empty() {
                    for (line, name) in reachability::unreachable_sections(&file, &sections) {
                        editor_diagnostics.push(editor_diagnostic(
                            DiagnosticCode::UnreachableSection,
                            Severity::Warning,
                            line,
                            format!("Section '=== {name} ===' is unreachable from the opening."),
                            name,
                            None,
                        ));
                    }
                }
            }
        }
        Err(error) => {
            analysis.through(error.line);
            errors.push(error);
        }
    }
    linter::append_legacy_text_diagnostics(&mut lint_diagnostics, lint_recovery.legacy_text_edits);
    let diagnostics = ordered_errors(errors)
        .into_iter()
        .map(error_json)
        .chain(lint_diagnostics.into_iter().map(lint_json))
        .chain(editor_diagnostics)
        .collect();
    analysis.into_output(diagnostics)
}

/// Validates source without building a snapshot or starting a session.
pub fn script_errors(source: &str) -> Vec<SyntaxError> {
    let mut errors = Vec::new();
    if let Err(error) =
        super::parse_document::<true, false>(source, None, None, None, Some(&mut errors), None)
    {
        errors.push(error);
    }
    ordered_errors(errors)
}

fn ordered_errors(mut errors: Vec<SyntaxError>) -> Vec<SyntaxError> {
    let invalid_names: HashSet<_> = errors
        .iter()
        .filter(|error| error.code == DiagnosticCode::InvalidSectionName)
        .filter_map(|error| error.params.target.as_deref())
        .map(ordinal_ignore_case_key)
        .collect();
    if !invalid_names.is_empty() {
        // A jump or call to a malformed declaration shares the declaration error.
        errors.retain(|error| {
            !(error.code == DiagnosticCode::MissingSection
                && matches!(
                    error.params.action,
                    Some(DiagnosticAction::Jump | DiagnosticAction::Call)
                )
                && error.params.target.as_deref().is_some_and(|target| {
                    with_ordinal_ignore_case_key(target, |key| invalid_names.contains(key))
                }))
        });
    }
    errors.sort_unstable_by(|left, right| {
        (
            left.line,
            left.column,
            left.code.as_str(),
            left.message.as_str(),
        )
            .cmp(&(
                right.line,
                right.column,
                right.code.as_str(),
                right.message.as_str(),
            ))
    });
    errors.dedup();
    errors
}

fn error_severity(error: &SyntaxError) -> Severity {
    if error.code == DiagnosticCode::ExternalSection {
        Severity::Information
    } else {
        Severity::Error
    }
}

fn error_json(error: SyntaxError) -> Json {
    Json::object([
        ("code", error.code.as_str().into()),
        ("line", error.line.into()),
        ("column", error.column.max(1).into()),
        ("message", error.full_message().into()),
        ("params", error.params.dump()),
        ("severity", Json::number(error_severity(&error) as u8)),
    ])
}

fn editor_diagnostic(
    code: DiagnosticCode,
    severity: Severity,
    line: u32,
    message: String,
    target: &str,
    count: Option<u32>,
) -> Json {
    Json::object([
        ("code", code.as_str().into()),
        ("line", line.into()),
        ("column", 1.into()),
        ("message", message.into()),
        (
            "params",
            DiagnosticParams {
                target: Some(target.into()),
                line: Some(line),
                count,
                ..DiagnosticParams::default()
            }
            .dump(),
        ),
        ("severity", Json::number(severity as u8)),
    ])
}

fn undeclared_speakers(file: &Script, errors: &[SyntaxError], output: &mut Vec<Json>) {
    let known: HashSet<_> = file
        .speakers_by_alias
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    let ambiguous: HashSet<_> = errors
        .iter()
        .filter(|error| error.code == DiagnosticCode::AmbiguousSpeaker)
        .filter_map(|error| error.params.target.as_deref())
        .collect();
    let mut uses: HashMap<&str, (u32, u32)> = HashMap::new();
    for step in &file.steps {
        let StepKind::Text {
            speaker: Some(name),
            ..
        } = &step.kind
        else {
            continue;
        };
        let name = name.as_str();
        if !name.is_empty() && !known.contains(name) && !ambiguous.contains(name) {
            let row = uses.entry(name).or_insert((step.line_number, 0));
            row.0 = row.0.min(step.line_number);
            row.1 += 1;
        }
    }
    let mut uses: Vec<_> = uses.into_iter().collect();
    uses.sort_unstable_by_key(|(name, (line, _))| (*line, *name));
    for (name, (line, count)) in uses {
        output.push(editor_diagnostic(
            DiagnosticCode::UndeclaredSpeaker,
            Severity::Hint,
            line,
            format!("Speaker '{name}' is not declared in any @speaker definition ({count} lines)."),
            name,
            Some(count),
        ));
    }
}

fn lint_json(diagnostic: Diagnostic) -> Json {
    let Json::Object(mut fields) = diagnostic.dump() else {
        unreachable!("diagnostics are represented as objects")
    };
    fields.push((
        "params".into(),
        DiagnosticParams::at(diagnostic.line).dump(),
    ));
    Json::Object(fields)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum LineKind {
    Unknown,
    Blank,
    Header,
    SpeakerDeclaration,
    Dialogue,
    Narration,
    Translation,
    Command,
    Option,
    OptionTranslation,
    Jump,
    Section,
    Attachment,
    Call,
    Return,
    End,
    Break,
    RawContinuation,
    LanguageDeclaration,
}

impl LineKind {
    pub(super) fn from_flow(flow: FlowType) -> Self {
        match flow {
            FlowType::Jump => Self::Jump,
            FlowType::Call => Self::Call,
            FlowType::Return => Self::Return,
            FlowType::Break => Self::Break,
            FlowType::End => Self::End,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Unknown => "unknown",
            Self::Blank => "blank",
            Self::Header => "header",
            Self::SpeakerDeclaration => "speaker_declaration",
            Self::Dialogue => "dialogue",
            Self::Narration => "narration",
            Self::Translation => "translation",
            Self::Command => "command",
            Self::Option => "option",
            Self::OptionTranslation => "option_translation",
            Self::Jump => "jump",
            Self::Section => "section",
            Self::Attachment => "attachment",
            Self::Call => "call",
            Self::Return => "return",
            Self::End => "end",
            Self::Break => "break",
            Self::RawContinuation => "raw_continuation",
            Self::LanguageDeclaration => "language_declaration",
        }
    }
}

pub(crate) struct Section {
    pub name: String,
    pub start: u32,
    pub end: u32,
}

impl Section {
    pub(crate) fn dump(self) -> Json {
        Json::object([
            ("name", self.name.into()),
            ("startLine", self.start.into()),
            ("endLine", self.end.into()),
        ])
    }
}

pub(crate) fn recover_script(
    source: &str,
    project: Option<&ProjectContext>,
) -> (Vec<Section>, Option<Script>) {
    let mut analysis = Analysis {
        sections_only: true,
        ..Default::default()
    };
    let parsed = super::parse_document::<true, true>(
        source,
        None,
        Some(&mut super::LintRecovery::default()),
        Some(&mut analysis),
        Some(&mut Vec::new()),
        project,
    )
    .ok()
    .map(|(script, _)| script);
    (analysis.sections, parsed)
}

pub struct AnalysisTransfer {
    pub line: u32,
    pub kind: &'static str,
    pub target: String,
}

impl AnalysisTransfer {
    fn dump(self) -> Json {
        Json::object([
            ("line", self.line.into()),
            ("kind", self.kind.into()),
            ("target", self.target.into()),
        ])
    }
}

pub struct AnalysisTag {
    pub line: u32,
    pub column: u32,
    pub end_line: u32,
    pub end_column: u32,
    pub name: String,
}

impl AnalysisTag {
    fn dump(self) -> Json {
        Json::object([
            ("line", self.line.into()),
            ("column", self.column.into()),
            ("endLine", self.end_line.into()),
            ("endColumn", self.end_column.into()),
            ("name", self.name.into()),
        ])
    }
}

pub struct AnalysisSpeaker {
    pub line: u32,
    pub id: String,
    pub names: Vec<(String, String)>,
}

impl AnalysisSpeaker {
    fn dump(self) -> Json {
        Json::object([
            ("line", self.line.into()),
            ("id", self.id.into()),
            (
                "names",
                Json::Object(
                    self.names
                        .into_iter()
                        .map(|(lang, name)| (lang, name.into()))
                        .collect(),
                ),
            ),
        ])
    }
}

pub struct AnalysisLanguage {
    pub line: u32,
    pub name: String,
    pub value: String,
}

impl AnalysisLanguage {
    fn dump(self) -> Json {
        Json::object([
            ("line", self.line.into()),
            ("name", self.name.into()),
            ("value", self.value.into()),
        ])
    }
}

pub(crate) struct AnalysisOutput {
    pub full: bool,
    pub complete: bool,
    pub sections: Vec<Section>,
    pub speakers: Vec<AnalysisSpeaker>,
    pub languages: Vec<AnalysisLanguage>,
    pub diagnostics: Vec<Json>,
    pub shared_speakers: Vec<Json>,
    pub transfers: Vec<AnalysisTransfer>,
    pub lines: Vec<LineKind>,
    pub tags: Vec<AnalysisTag>,
}

impl AnalysisOutput {
    fn into_json(self) -> Json {
        let sections = self.sections.into_iter().map(Section::dump).collect();
        let speakers = self
            .speakers
            .into_iter()
            .map(AnalysisSpeaker::dump)
            .collect();
        let languages = self
            .languages
            .into_iter()
            .map(AnalysisLanguage::dump)
            .collect();
        let mut fields = vec![
            ("complete".into(), self.complete.into()),
            ("sections".into(), Json::Array(sections)),
            ("speakers".into(), Json::Array(speakers)),
            (
                if self.full {
                    "languages"
                } else {
                    "languageDeclarations"
                }
                .into(),
                Json::Array(languages),
            ),
            ("diagnostics".into(), Json::Array(self.diagnostics)),
        ];
        if !self.shared_speakers.is_empty() {
            fields.push(("sharedSpeakers".into(), Json::Array(self.shared_speakers)));
        }
        if !self.full {
            return Json::Object(fields);
        }
        let transfers = self
            .transfers
            .into_iter()
            .map(AnalysisTransfer::dump)
            .collect();
        let lines = self
            .lines
            .into_iter()
            .enumerate()
            .map(|(index, kind)| {
                Json::object([
                    ("line", Json::number(index + 1)),
                    ("kind", kind.as_str().into()),
                ])
            })
            .collect();
        let tags = self.tags.into_iter().map(AnalysisTag::dump).collect();
        fields.extend([
            ("transfers".into(), Json::Array(transfers)),
            ("lines".into(), Json::Array(lines)),
            ("tags".into(), Json::Array(tags)),
        ]);
        Json::Object(fields)
    }

    fn estimated_json_len(&self) -> usize {
        let mut capacity = 128;
        for section in &self.sections {
            capacity += 48 + section.name.len();
        }
        for speaker in &self.speakers {
            capacity += 48 + speaker.id.len();
            for (lang, name) in &speaker.names {
                capacity += lang.len() + name.len() + 6;
            }
        }
        for lang in &self.languages {
            capacity += 48 + lang.name.len() + lang.value.len();
        }
        for diagnostic in &self.diagnostics {
            capacity += diagnostic.estimated_len() + 1;
        }
        for shared in &self.shared_speakers {
            capacity += shared.estimated_len() + 1;
        }
        if self.full {
            for transfer in &self.transfers {
                capacity += 48 + transfer.kind.len() + transfer.target.len();
            }
            capacity += self.lines.len() * 38;
            for tag in &self.tags {
                capacity += 68 + tag.name.len();
            }
        }
        capacity
    }

    fn to_json_string(&self) -> String {
        let mut out = String::with_capacity(self.estimated_json_len());
        out.push_str(if self.complete {
            "{\"complete\":true,\"sections\":["
        } else {
            "{\"complete\":false,\"sections\":["
        });
        for (i, section) in self.sections.iter().enumerate() {
            if i != 0 {
                out.push(',');
            }
            out.push_str("{\"name\":");
            json::quote(&mut out, &section.name);
            out.push_str(",\"startLine\":");
            push_u32(&mut out, section.start);
            out.push_str(",\"endLine\":");
            push_u32(&mut out, section.end);
            out.push('}');
        }
        out.push_str("],\"speakers\":[");
        for (i, speaker) in self.speakers.iter().enumerate() {
            if i != 0 {
                out.push(',');
            }
            out.push_str("{\"line\":");
            push_u32(&mut out, speaker.line);
            out.push_str(",\"id\":");
            json::quote(&mut out, &speaker.id);
            out.push_str(",\"names\":{");
            for (j, (lang, name)) in speaker.names.iter().enumerate() {
                if j != 0 {
                    out.push(',');
                }
                json::quote(&mut out, lang);
                out.push(':');
                json::quote(&mut out, name);
            }
            out.push_str("}}");
        }
        out.push_str(if self.full {
            "],\"languages\":["
        } else {
            "],\"languageDeclarations\":["
        });
        for (i, lang) in self.languages.iter().enumerate() {
            if i != 0 {
                out.push(',');
            }
            out.push_str("{\"line\":");
            push_u32(&mut out, lang.line);
            out.push_str(",\"name\":");
            json::quote(&mut out, &lang.name);
            out.push_str(",\"value\":");
            json::quote(&mut out, &lang.value);
            out.push('}');
        }
        out.push_str("],\"diagnostics\":[");
        for (i, diagnostic) in self.diagnostics.iter().enumerate() {
            if i != 0 {
                out.push(',');
            }
            diagnostic.write_to(&mut out);
        }
        out.push(']');
        if !self.shared_speakers.is_empty() {
            out.push_str(",\"sharedSpeakers\":[");
            for (i, shared) in self.shared_speakers.iter().enumerate() {
                if i != 0 {
                    out.push(',');
                }
                shared.write_to(&mut out);
            }
            out.push(']');
        }
        if self.full {
            out.push_str(",\"transfers\":[");
            for (i, transfer) in self.transfers.iter().enumerate() {
                if i != 0 {
                    out.push(',');
                }
                out.push_str("{\"line\":");
                push_u32(&mut out, transfer.line);
                out.push_str(",\"kind\":\"");
                out.push_str(transfer.kind);
                out.push_str("\",\"target\":");
                json::quote(&mut out, &transfer.target);
                out.push('}');
            }
            out.push_str("],\"lines\":[");
            for (index, kind) in self.lines.iter().enumerate() {
                if index != 0 {
                    out.push(',');
                }
                out.push_str("{\"line\":");
                push_usize(&mut out, index + 1);
                out.push_str(",\"kind\":\"");
                out.push_str(kind.as_str());
                out.push_str("\"}");
            }
            out.push_str("],\"tags\":[");
            for (i, tag) in self.tags.iter().enumerate() {
                if i != 0 {
                    out.push(',');
                }
                out.push_str("{\"line\":");
                push_u32(&mut out, tag.line);
                out.push_str(",\"column\":");
                push_u32(&mut out, tag.column);
                out.push_str(",\"endLine\":");
                push_u32(&mut out, tag.end_line);
                out.push_str(",\"endColumn\":");
                push_u32(&mut out, tag.end_column);
                out.push_str(",\"name\":");
                json::quote(&mut out, &tag.name);
                out.push('}');
            }
            out.push(']');
        }
        out.push('}');
        out
    }
}

fn push_u32(output: &mut String, value: u32) {
    push_usize(output, value as usize);
}

fn push_usize(output: &mut String, mut value: usize) {
    let mut buf = [0u8; 20];
    let mut pos = buf.len();
    loop {
        pos -= 1;
        buf[pos] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    output.push_str(std::str::from_utf8(&buf[pos..]).expect("ASCII digits"));
}

#[derive(Default)]
pub(super) struct Analysis {
    pub(super) full: bool,
    pub(super) sections_only: bool,
    pub(super) lines: Vec<LineKind>,
    pub(super) complete: bool,
    parsed_through: usize,
    section_open: bool,
    sections: Vec<Section>,
    transfers: Vec<AnalysisTransfer>,
    speakers: Vec<AnalysisSpeaker>,
    pub(super) shared_speakers: Vec<Json>,
    languages: Vec<AnalysisLanguage>,
    tags: Vec<AnalysisTag>,
}

impl Analysis {
    fn last_physical_line(&self, anchor: u32) -> usize {
        let i = (anchor as usize).min(self.lines.len());
        i + self.lines[i..]
            .iter()
            .take_while(|&&kind| kind == LineKind::RawContinuation)
            .count()
    }

    pub(super) fn through(&mut self, line: u32) {
        self.parsed_through = self.parsed_through.max(self.last_physical_line(line));
    }

    pub(super) fn kind(&mut self, line: u32, kind: LineKind) {
        if self.full {
            self.lines[line as usize - 1] = kind;
            self.through(line);
        }
    }

    pub(super) fn start_section(&mut self, name: &str, line: u32) {
        self.kind(line, LineKind::Section);
        self.sections.push(Section {
            name: name.into(),
            start: line,
            end: line,
        });
        self.section_open = true;
    }

    pub(super) fn end_section(&mut self, last: u32) {
        if std::mem::take(&mut self.section_open) {
            let section = self
                .sections
                .last_mut()
                .expect("an open section has a start");
            section.end = last.max(section.start);
        }
    }

    pub(super) fn language(&mut self, line: u32, name: &str, value: &str) {
        if self.sections_only {
            return;
        }
        self.kind(line, LineKind::LanguageDeclaration);
        self.languages.push(AnalysisLanguage {
            line,
            name: name.into(),
            value: value.into(),
        });
    }

    pub(super) fn read_ast(&mut self, file: &Script) {
        if self.full {
            self.read_analysis_detail(file);
        }
        self.speakers = file
            .speakers
            .iter()
            .map(|speaker| AnalysisSpeaker {
                line: speaker.line_number,
                id: speaker.id.as_deref().unwrap_or_default().into(),
                names: speaker.display_names.clone(),
            })
            .collect();
    }

    fn read_analysis_detail(&mut self, file: &Script) {
        let mut transfers: Vec<_> = file
            .steps
            .iter()
            .filter_map(|step| {
                let StepKind::Flow {
                    flow_type,
                    target_label,
                } = &step.kind
                else {
                    return None;
                };
                Some((
                    step.line_number,
                    *flow_type,
                    target_label.as_deref().unwrap_or_default(),
                ))
            })
            .collect();
        transfers.sort_by_key(|&(line, ..)| line);
        self.transfers = transfers
            .into_iter()
            .map(|(line, flow, target)| AnalysisTransfer {
                line,
                kind: LineKind::from_flow(flow).as_str(),
                target: target.into(),
            })
            .collect();

        let mut tags: Vec<_> = file.tags.iter().collect();
        tags.sort_by_key(|tag| tag.source_range);
        self.tags = tags
            .into_iter()
            .map(|tag| {
                let (line, column, end_line, end_column) = tag.source_range;
                AnalysisTag {
                    line,
                    column,
                    end_line,
                    end_column,
                    name: tag.name.clone(),
                }
            })
            .collect();
    }

    fn into_output(mut self, diagnostics: Vec<Json>) -> AnalysisOutput {
        let lines = if self.full {
            let parsed_lines = if self.complete {
                self.lines.len()
            } else {
                self.parsed_through
            };
            self.lines.truncate(parsed_lines);
            self.lines
        } else {
            Vec::new()
        };
        AnalysisOutput {
            full: self.full,
            complete: self.complete,
            sections: self.sections,
            speakers: self.speakers,
            languages: self.languages,
            diagnostics,
            shared_speakers: self.shared_speakers,
            transfers: self.transfers,
            lines,
            tags: self.tags,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_section_errors_with_later_references() {
        let source = "-> Missing\n=== Repeated ===\n  : Valid\n=== repeated ===\n  => Nowhere\n";
        let errors = script_errors(source);
        let actual: Vec<_> = errors
            .iter()
            .map(|error| (error.line, error.code, error.params.target.as_deref()))
            .collect();
        assert_eq!(
            actual,
            [
                (1, DiagnosticCode::MissingSection, Some("Missing")),
                (4, DiagnosticCode::DuplicateSection, Some("repeated")),
                (5, DiagnosticCode::MissingSection, Some("Nowhere")),
            ]
        );
    }

    #[test]
    fn invalid_section_suppresses_only_its_reference_in_read_only_diagnostics() {
        let source = "-> BAD name\n=== Bad Name ===\n  : Valid\n=> Different\n";
        let earlier = crate::parse(source).unwrap_err();
        assert_eq!(earlier.code, DiagnosticCode::MissingSection);
        assert_eq!(earlier.line, 1);

        let errors = script_errors(source);
        assert_eq!(errors.len(), 2);
        assert_eq!(errors[0].code, DiagnosticCode::InvalidSectionName);
        assert_eq!(errors[0].params.target.as_deref(), Some("Bad Name"));
        assert_eq!(errors[1].code, DiagnosticCode::MissingSection);
        assert_eq!(errors[1].params.target.as_deref(), Some("Different"));
    }

    #[test]
    fn a_later_unterminated_fence_preserves_the_earlier_parse_failure() {
        let snapshot = analyze("@primaryLang: ja\n.\n: '''\n");
        assert_eq!(snapshot.get("complete"), Some(&false.into()));
        let lines = snapshot.get("lines").and_then(Json::as_array).unwrap();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[1].get("kind").and_then(Json::as_str), Some("unknown"));
        let diagnostics = snapshot
            .get("diagnostics")
            .and_then(Json::as_array)
            .unwrap();
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(diagnostics[0].get("line"), Some(&2.into()));
        assert_eq!(diagnostics[1].get("line"), Some(&3.into()));
    }

    #[test]
    fn recovers_independent_errors_inside_and_after_an_option() {
        let source = "\u{feff}@defaultLang: zh\r\n#choice\n  * [First]\r\n    : before\n    #else\n    => MissingInside\n  + [Second]\n    #.wait(seconds=bad)\n    -> Included\n=== Included ===\n  : reached\n-> MissingOutside";
        let snapshot = analyze(source);
        assert_eq!(snapshot.get("complete"), Some(&true.into()));
        let diagnostics = snapshot
            .get("diagnostics")
            .and_then(Json::as_array)
            .unwrap();
        let positions: Vec<_> = diagnostics
            .iter()
            .filter(|entry| entry.get("severity") == Some(&1.into()))
            .map(|entry| {
                (
                    entry.get("line").unwrap().clone(),
                    entry.get("code").unwrap().clone(),
                )
            })
            .collect();
        assert_eq!(
            positions,
            [
                (5.into(), "syntax_error".into()),
                (6.into(), "missing_section".into()),
                (8.into(), "syntax_error".into()),
                (12.into(), "missing_section".into()),
            ]
        );
        let strict = crate::parse(source).unwrap_err();
        assert_eq!(strict.line, 5);
    }

    #[test]
    fn compact_symbols_match_full_and_speaker_hint_reports_first_use_and_count() {
        let source = "\u{feff}@defaultLang: zh\n店主: First\n: pause\n店主: Second\n-> sample\n=== sample ===\n  : '''\n  raw text\n  '''";
        let full = analyze(source);
        let compact = analyze_with_project(source, &ProjectContext::default(), false);
        for key in ["complete", "sections", "speakers", "diagnostics"] {
            assert_eq!(compact.get(key), full.get(key));
        }
        assert!(!["lines", "transfers", "tags"]
            .iter()
            .any(|key| compact.get(key).is_some()));
        assert_eq!(compact.get("languageDeclarations"), full.get("languages"));
        let diagnostics = compact.get("diagnostics").and_then(Json::as_array).unwrap();
        let hint = diagnostics
            .iter()
            .find(|entry| entry.get("code") == Some(&"undeclared_speaker".into()))
            .unwrap();
        assert_eq!(hint.get("severity"), Some(&4.into()));
        assert_eq!(hint.get("line"), Some(&2.into()));
        assert_eq!(
            hint.get("params").and_then(|p| p.get("count")),
            Some(&2.into())
        );
    }

    #[test]
    fn direct_json_matches_dom_stringify_across_full_and_compact_modes() {
        let rich_source = concat!(
            "@defaultLang: ja\n",
            "@primaryLang: ja\n",
            "@secondaryLang: en\n",
            "@speaker hero [主人公] { ja: \"勇者 \\\"光\\\"\", en: \"Hero\\t\\\\Light\" }\n",
            "hero: こんにちは [fx speed=1.5] 世界 😀\n",
            "  @en: Hello \"world\"\n",
            "店主: 未宣言スピーカー\n",
            "-> Scene_1\n",
            "=== Scene_1 ===\n",
            "  hero: '''\n",
            "  raw \"line\" \\ with unicode 日本語\n",
            "  '''\n",
            "  => Helper\n",
            "  -> MissingTarget\n",
            "=== Helper ===\n",
            "  : helper [sfx name=\"bell\"]\n",
            "  -> return\n",
            "=== Unused ===\n",
            "  : never reached\n",
        );

        assert_eq!(analyze_json(rich_source), analyze(rich_source).stringify());

        let mut ctx = ProjectContext::new(
            vec![crate::ExternalSection {
                name: "MissingTarget".into(),
                path: "other/chapter.ktr".into(),
                line: 12,
            }],
            vec![crate::SharedSpeaker {
                source: "@speaker guide [案内] { ja: \"案内人\", en: \"Guide\" }".into(),
                path: "shared/speakers.ktr".into(),
                line: 3,
            }],
        );
        ctx.set_active(true);

        assert_eq!(
            analyze_with_project_json(rich_source, &ctx, true),
            analyze_with_project(rich_source, &ctx, true).stringify()
        );
        assert_eq!(
            analyze_with_project_json(rich_source, &ctx, false),
            analyze_with_project(rich_source, &ctx, false).stringify()
        );

        let unterminated_fence = "@primaryLang: ja\n.\n: '''\nunterminated 日本語\n";
        assert_eq!(
            analyze_json(unterminated_fence),
            analyze(unterminated_fence).stringify()
        );
        assert_eq!(
            analyze_with_project_json(unterminated_fence, &ProjectContext::default(), false),
            analyze_with_project(unterminated_fence, &ProjectContext::default(), false).stringify()
        );
    }
}
