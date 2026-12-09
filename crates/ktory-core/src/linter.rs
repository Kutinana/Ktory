use crate::ast::{
    eq_ci, get_ci, FlowType, Script, SectionIndex, SectionLanguages, StepId, StepKind, SyntaxError,
    TagValue, TextSegment,
};
use crate::dotnet::ordinal_ignore_case_key;
use crate::locale::locale_candidates;
use crate::parser::{parse_lint_document, LintRecovery};
use crate::{Diagnostic, DiagnosticAction, DiagnosticCode, Severity, SourceEdit, TagDeclarations};
use std::collections::{HashMap, HashSet};

#[cfg(feature = "incremental-lint")]
mod incremental;
pub(crate) mod legacy_text;

#[cfg(feature = "incremental-lint")]
pub use incremental::{IncrementalLint, LintUpdate};

pub fn lint(source: &str, declarations: Option<&TagDeclarations>) -> Vec<Diagnostic> {
    if source.trim().is_empty() {
        return Vec::new();
    }
    let mut recovery = LintRecovery::default();
    let mut diagnostics = match parse_lint_document(source, None, &mut recovery) {
        Ok((file, sections)) if recovery.legacy_guard_diagnostics.is_empty() => {
            lint_document(&file, &sections, declarations)
        }
        Ok(_) => Vec::new(),
        Err(error) => vec![syntax_diagnostic(error)],
    };
    append_legacy_diagnostics(&mut diagnostics, recovery);
    diagnostics
}

/// Locate retired Markdown and Ruby sugar in the script's text positions.
pub fn legacy_text_edits(source: &str) -> Vec<SourceEdit> {
    let mut recovery = LintRecovery::default();
    let _ = parse_lint_document(source, None, &mut recovery);
    recovery.legacy_text_edits
}

fn append_legacy_diagnostics(diagnostics: &mut Vec<Diagnostic>, recovery: LintRecovery) {
    diagnostics.extend(recovery.legacy_guard_diagnostics);
    append_legacy_text_diagnostics(diagnostics, recovery.legacy_text_edits);
}

pub(crate) fn append_legacy_text_diagnostics(
    diagnostics: &mut Vec<Diagnostic>,
    edits: Vec<SourceEdit>,
) {
    diagnostics.extend(edits.into_iter().map(|edit| {
        Diagnostic::new(
            Severity::Error,
            "KTR_E014",
            "Legacy Markdown/Ruby text markup. Use an inline Ktory tag.",
            edit.line,
            edit.column,
        )
        .with_end(edit.end_line, edit.end_column)
        .with_fix(edit)
    }));
}

fn syntax_diagnostic(error: SyntaxError) -> Diagnostic {
    let line = error.line.max(1);
    let col = error.column.max(1);
    Diagnostic::new(Severity::Error, classify(&error), error.message, line, col)
        .with_end(line, col + 1)
}

pub(crate) fn lint_document(
    file: &Script,
    sections: &SectionIndex,
    declarations: Option<&TagDeclarations>,
) -> Vec<Diagnostic> {
    lint_bound_document(file, Some(sections), declarations)
}

pub(crate) fn lint_editor_document(file: &Script) -> Vec<Diagnostic> {
    lint_bound_document(file, None, None)
}

fn lint_bound_document(
    file: &Script,
    sections: Option<&SectionIndex>,
    declarations: Option<&TagDeclarations>,
) -> Vec<Diagnostic> {
    let mut output = Vec::new();
    unreachable(file, &mut output);
    if let Some(sections) = sections {
        unreferenced(file, sections, &mut output);
    }
    missing_translations(file, &mut output);
    if sections.is_some() {
        speakers(file, &mut output);
    }
    trailing_inline_waits(file, &mut output);
    for block in &file.blocks {
        if !block.is_root && block.steps.is_empty() {
            warn(
                &mut output,
                "KTR_W006",
                format!("Section '=== {} ===' is empty.", block.label),
                block.start_line_number.max(1),
            );
        }
    }
    if let Some(declarations) = declarations {
        if !file.tag_check_disabled {
            crate::declarations::check_tags(file, declarations, &mut output);
        }
    }
    output
}

fn classify(error: &SyntaxError) -> &'static str {
    match error.code {
        DiagnosticCode::DuplicateSection => return "KTR_E010",
        DiagnosticCode::MissingSection => {
            return match error.params.action {
                Some(DiagnosticAction::Jump | DiagnosticAction::Call) => "KTR_E004",
                _ => "KTR_E001",
            };
        }
        DiagnosticCode::InvalidSectionName => return "KTR_E001",
        _ => {}
    }
    let message = &error.message;
    // ClassifyErrorCode uses ordinal case-insensitive substring comparison,
    // not Unicode lowercase folding (which would treat Kelvin K differently).
    let contains = |needle: &str| {
        let n = needle.chars().count();
        message.char_indices().any(|(offset, _)| {
            let text = &message[offset..];
            let end = text.char_indices().nth(n).map_or(text.len(), |(i, _)| i);
            eq_ci(&text[..end], needle)
        })
    };
    if [
        "Inline ",
        "Unknown inline ",
        "Unterminated inline ",
        "Unclosed inline ",
        "Invalid arguments in inline ",
    ]
    .iter()
    .any(|start| message.starts_with(start))
    {
        "KTR_E013"
    } else if message.starts_with("Unterminated raw text fence") {
        "KTR_E012"
    } else if ["#parallel", "#lane", "parallel and lane headers"]
        .iter()
        .any(|s| contains(s))
    {
        "KTR_E011"
    } else if contains("unrecognized control flow") {
        "KTR_E002"
    } else if contains("has no target specified") {
        "KTR_E003"
    } else if contains("cannot be combined with an indented branch body") {
        "KTR_E006"
    } else if contains("decorator has no preceding anchor") {
        "KTR_E007"
    } else if contains("speaker") {
        "KTR_E008"
    } else if contains("forbidden block markdown") {
        "KTR_E009"
    } else {
        "KTR_E001"
    }
}

fn warn(out: &mut Vec<Diagnostic>, code: &str, message: String, line: u32) {
    out.push(Diagnostic::new(Severity::Warning, code, message, line, 1));
}

fn trailing_inline_waits(file: &Script, out: &mut Vec<Diagnostic>) {
    for step in &file.steps {
        let StepKind::Text {
            text_variant_segments,
            ..
        } = &step.kind
        else {
            continue;
        };
        for (_, segments) in text_variant_segments {
            for segment in segments.iter().rev() {
                match segment {
                    TextSegment::Text { content, .. } if !content.trim().is_empty() => break,
                    TextSegment::Tag(id) if file[*id].name == "wait" => {
                        let (line, column, end_line, end_column) = file[*id].source_range;
                        out.push(Diagnostic::new(
                            Severity::Warning,
                            "KTR_W015",
                            "Sentence-final inline wait; consider a line-end .wait(...) decorator.",
                            line, column,
                        ).with_end(end_line, end_column));
                    }
                    _ => {}
                }
            }
        }
    }
}

fn unreachable(file: &Script, out: &mut Vec<Diagnostic>) {
    fn check(file: &Script, steps: &[StepId], label: &str, out: &mut Vec<Diagnostic>) {
        let mut terminal = None;
        for &id in steps {
            let step = &file[id];
            if let Some(line) = terminal {
                warn(
                    out,
                    "KTR_W001",
                    format!(
                        "Unreachable code in section '=== {label} ==='. Step at line {} appears after terminal control flow at line {line}.",
                        step.line_number
                    ),
                    step.line_number,
                );
            } else if matches!(
                step.kind,
                StepKind::Flow {
                    flow_type: FlowType::Return | FlowType::End,
                    ..
                }
            ) {
                terminal = Some(step.line_number);
            }
            for &item in step.container_items() {
                check(file, &file[item].inline_steps, label, out);
            }
            for branch in step.conditional_branches() {
                check(file, &branch.steps, label, out);
            }
        }
    }
    for block in file.blocks.iter().filter(|block| !block.is_root) {
        check(file, &block.steps, &block.label, out);
    }
}

fn visit(file: &Script, ids: &[StepId], f: &mut impl FnMut(StepId)) {
    for &id in ids {
        f(id);
        for &item in file[id].container_items() {
            visit(file, &file[item].inline_steps, f);
        }
        for branch in file[id].conditional_branches() {
            visit(file, &branch.steps, f);
        }
    }
}

fn unreferenced(file: &Script, sections: &SectionIndex, out: &mut Vec<Diagnostic>) {
    if file.blocks.len() == 1 {
        return;
    }
    let mut referenced = vec![false; file.blocks.len()];
    let mut mark = |name: &str| {
        if let Some(block) = sections.find(name) {
            referenced[block.0 as usize] = true;
        }
    };
    for block in &file.blocks {
        visit(file, &block.steps, &mut |id| {
            let step = &file[id];
            for &tag_id in &step.tags {
                let tag = &file[tag_id];
                if eq_ci(&tag.name, "track") {
                    if let Some(TagValue::String(name)) = get_ci(&tag.named_args, "source") {
                        mark(name);
                    }
                }
            }
            if let StepKind::Flow {
                target_label: Some(name),
                ..
            } = &step.kind
            {
                mark(name);
            } else if let StepKind::Container { items, .. } = &step.kind {
                for &item in items {
                    if let Some(jump) = file[item].target_jump {
                        if let StepKind::Flow {
                            target_label: Some(name),
                            ..
                        } = &file[jump].kind
                        {
                            mark(name);
                        }
                    }
                }
            }
        });
    }
    for (block, referenced) in file.blocks.iter().zip(referenced) {
        if !block.is_root && !referenced {
            warn(
                out,
                "KTR_W002",
                format!(
                    "Section '=== {} ===' is defined but never referenced.",
                    block.label
                ),
                block.start_line_number.max(1),
            );
        }
    }
}

fn translation_gaps<'a>(
    variants: &'a [(String, String)],
    languages: &'a SectionLanguages,
) -> impl Iterator<Item = (&'a str, &'static str, &'static str)> + 'a {
    let has_variants = variants.iter().any(|(key, _)| !key.is_empty());
    [
        (&languages.default_language, "default", "KTR_W003"),
        (&languages.primary_language, "fixed primary", "KTR_W013"),
        (&languages.secondary_language, "fixed secondary", "KTR_W014"),
    ]
    .into_iter()
    .filter_map(move |(locale, role, code)| {
        let locale = locale.as_deref()?;
        if !has_variants || (role == "fixed secondary" && eq_ci(locale, "off")) {
            return None;
        }
        let translated = |candidate: &str| {
            let bare_is_candidate = languages.default_language.as_deref() == Some(candidate);
            variants.iter().any(|(key, value)| {
                (key == candidate || bare_is_candidate && key.is_empty()) && !value.is_empty()
            })
        };
        let present = if role == "default" {
            translated(locale)
        } else {
            locale_candidates(locale).any(translated)
        };
        (!present).then_some((locale, role, code))
    })
}

fn missing_translations(file: &Script, out: &mut Vec<Diagnostic>) {
    if !file.has_localization {
        return;
    }
    for block in &file.blocks {
        let mut check = |variants: &[(String, String)], subject: &str, line: u32| {
            for (locale, role, code) in translation_gaps(variants, &block.languages) {
                warn(
                    out,
                    code,
                    format!(
                        "{subject} at line {line} in section '{}' is missing translation for {role} language '{locale}'.",
                        block.label
                    ),
                    line,
                );
            }
        };
        fn scan(
            file: &Script,
            ids: &[StepId],
            check: &mut impl FnMut(&[(String, String)], &str, u32),
        ) {
            for &id in ids {
                let step = &file[id];
                match &step.kind {
                    StepKind::Text { text_variants, .. } => {
                        check(text_variants, "Dialogue line", step.line_number)
                    }
                    StepKind::Container { items, .. } => {
                        for &id in items {
                            let item = &file[id];
                            check(&item.label_variants, "Option item", item.line_number);
                            scan(file, &item.inline_steps, check);
                        }
                    }
                    StepKind::Conditional { branches } => {
                        for branch in branches {
                            scan(file, &branch.steps, check);
                        }
                    }
                    _ => {}
                }
            }
        }
        scan(file, &block.steps, &mut check);
    }
}

fn speakers(file: &Script, out: &mut Vec<Diagnostic>) {
    if file.speakers.is_empty() {
        return;
    }
    let declared_aliases = file
        .speakers
        .iter()
        .flat_map(|speaker| speaker.aliases.iter().map(String::as_str))
        .collect::<HashSet<_>>();
    let mut folded_names = HashMap::new();
    let mut undeclared = Vec::new();
    for block in &file.blocks {
        visit(file, &block.steps, &mut |id| {
            let step = &file[id];
            if let StepKind::Text {
                speaker: Some(name),
                ..
            } = &step.kind
            {
                if !name.is_empty() {
                    let name = name.as_str();
                    folded_names
                        .entry(name)
                        .or_insert_with(|| ordinal_ignore_case_key(name));
                    if !declared_aliases.contains(name) {
                        undeclared.push((name, step.line_number));
                    }
                }
            }
        });
    }
    // Unused declarations use ordinal case folding. Resolving a dialogue name
    // to a declared alias above uses exact matching.
    let used = folded_names
        .values()
        .map(String::as_str)
        .collect::<HashSet<_>>();
    for sp in &file.speakers {
        let is_used = sp
            .aliases
            .iter()
            .map(String::as_str)
            .chain(sp.id.as_deref())
            .any(|name| used.contains(ordinal_ignore_case_key(name).as_str()));
        if !is_used {
            let name = sp
                .id
                .as_deref()
                .or_else(|| sp.display_names.first().map(|(_, v)| v.as_str()))
                .unwrap_or("unknown");
            warn(
                out,
                "KTR_W004",
                format!(
                    "Speaker '{name}' declared at line {} is never used.",
                    sp.line_number
                ),
                sp.line_number,
            );
        }
    }
    let mut reported = HashSet::new();
    for (name, line) in undeclared {
        if reported.insert((folded_names[name].as_str(), line)) {
            warn(
                out,
                "KTR_W005",
                format!("Speaker '{name}' is not declared in any @speaker definition."),
                line,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn linter_counts_choice_and_track_references_without_normalizing_section_names() {
        let source = concat!(
            "-> ÉTÉ\n",
            "#choice\n",
            "  + [Branch] => JUNCTION\n",
            "#.track(AuX)\n",
            "=== été ===\n",
            "  : first\n",
            "=== Junction ===\n",
            "  -> return\n",
            "=== Aux ===\n",
            "  : auxiliary\n",
            "=== e\u{301}te\u{301} ===\n",
            "  : separate name\n",
            "=== Another ===\n",
            "  : also unused",
        );

        let diagnostics = lint(source, None);
        assert_eq!(
            diagnostics,
            [
                Diagnostic::new(
                    Severity::Warning,
                    "KTR_W002",
                    "Section '=== e\u{301}te\u{301} ===' is defined but never referenced.",
                    11,
                    1,
                ),
                Diagnostic::new(
                    Severity::Warning,
                    "KTR_W002",
                    "Section '=== Another ===' is defined but never referenced.",
                    13,
                    1,
                ),
            ]
        );
    }

    #[test]
    fn linter_distinguishes_unused_speakers_from_case_sensitive_undeclared_aliases() {
        let source = concat!(
            "@speaker alice: en=Élodie\n",
            "@speaker bob: en=Bob\n",
            "éLODIE: first\n",
            "ALICE: second\n",
            "éLODIE: third",
        );

        let diagnostics = lint(source, None);
        assert_eq!(
            diagnostics,
            [
                Diagnostic::new(
                    Severity::Warning,
                    "KTR_W004",
                    "Speaker 'bob' declared at line 2 is never used.",
                    2,
                    1,
                ),
                Diagnostic::new(
                    Severity::Warning,
                    "KTR_W005",
                    "Speaker 'éLODIE' is not declared in any @speaker definition.",
                    3,
                    1,
                ),
                Diagnostic::new(
                    Severity::Warning,
                    "KTR_W005",
                    "Speaker 'ALICE' is not declared in any @speaker definition.",
                    4,
                    1,
                ),
                Diagnostic::new(
                    Severity::Warning,
                    "KTR_W005",
                    "Speaker 'éLODIE' is not declared in any @speaker definition.",
                    5,
                    1,
                ),
            ]
        );
    }
}
