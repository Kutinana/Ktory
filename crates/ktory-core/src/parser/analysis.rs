use crate::ast::{FlowType, Script, StepKind, SyntaxError};
use crate::dotnet::{ordinal_ignore_case_key, with_ordinal_ignore_case_key};
use crate::json::Json;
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

/// Read-only analysis for editor clients. Compact replies carry diagnostics and
/// symbols, omitting the per-line projection and tag ranges used by the CLI.
pub fn analyze_with_project(source: &str, project: &ProjectContext, full: bool) -> Json {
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
    analysis.dump(diagnostics)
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

pub(crate) fn recover_sections(source: &str) -> Vec<Section> {
    let mut analysis = Analysis {
        sections_only: true,
        ..Default::default()
    };
    let _ = super::parse_document::<true, true>(
        source,
        None,
        Some(&mut super::LintRecovery::default()),
        Some(&mut analysis),
        Some(&mut Vec::new()),
        None,
    );
    analysis.sections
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
    transfers: Vec<Json>,
    speakers: Vec<Json>,
    pub(super) shared_speakers: Vec<Json>,
    languages: Vec<Json>,
    tags: Vec<Json>,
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
        self.languages.push(Json::object([
            ("line", line.into()),
            ("name", name.into()),
            ("value", value.into()),
        ]));
    }

    pub(super) fn read_ast(&mut self, file: &Script) {
        if self.full {
            self.read_analysis_detail(file);
        }
        self.speakers = file
            .speakers
            .iter()
            .map(|speaker| {
                Json::object([
                    ("line", speaker.line_number.into()),
                    ("id", speaker.id.as_deref().unwrap_or_default().into()),
                    (
                        "names",
                        Json::Object(
                            speaker
                                .display_names
                                .iter()
                                .map(|(lang, name)| (lang.clone(), name.as_str().into()))
                                .collect(),
                        ),
                    ),
                ])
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
            .map(|(line, flow, target)| {
                Json::object([
                    ("line", line.into()),
                    ("kind", LineKind::from_flow(flow).as_str().into()),
                    ("target", target.into()),
                ])
            })
            .collect();

        let mut tags: Vec<_> = file.tags.iter().collect();
        tags.sort_by_key(|tag| tag.source_range);
        self.tags = tags
            .into_iter()
            .map(|tag| {
                let (line, column, end_line, end_column) = tag.source_range;
                Json::object([
                    ("line", line.into()),
                    ("column", column.into()),
                    ("endLine", end_line.into()),
                    ("endColumn", end_column.into()),
                    ("name", tag.name.as_str().into()),
                ])
            })
            .collect();
    }

    fn dump(self, diagnostics: Vec<Json>) -> Json {
        let sections = self.sections.into_iter().map(Section::dump).collect();
        let mut fields = vec![
            ("complete".into(), self.complete.into()),
            ("sections".into(), Json::Array(sections)),
            ("speakers".into(), Json::Array(self.speakers)),
            (
                if self.full {
                    "languages"
                } else {
                    "languageDeclarations"
                }
                .into(),
                Json::Array(self.languages),
            ),
            ("diagnostics".into(), Json::Array(diagnostics)),
        ];
        if !self.shared_speakers.is_empty() {
            fields.push(("sharedSpeakers".into(), Json::Array(self.shared_speakers)));
        }
        if !self.full {
            return Json::Object(fields);
        }
        let parsed_lines = if self.complete {
            self.lines.len()
        } else {
            self.parsed_through
        };
        let lines = self
            .lines
            .into_iter()
            .take(parsed_lines)
            .enumerate()
            .map(|(index, kind)| {
                Json::object([
                    ("line", Json::number(index + 1)),
                    ("kind", kind.as_str().into()),
                ])
            })
            .collect();
        fields.extend([
            ("transfers".into(), Json::Array(self.transfers)),
            ("lines".into(), Json::Array(lines)),
            ("tags".into(), Json::Array(self.tags)),
        ]);
        Json::Object(fields)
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
}
