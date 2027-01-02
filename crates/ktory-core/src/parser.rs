use std::borrow::Cow;
use std::collections::HashMap;

use crate::ast::*;
use crate::dotnet::{eq_regex_ci, section_name_character};
use crate::locale::normalize_locale;
use crate::text::{self, RawSpanEnds, RawText};
use crate::{Diagnostic, ProjectContext, Severity, SourceEdit};

mod analysis;
mod guard_migration;
pub use analysis::{
    analyze, analyze_json, analyze_with_project, analyze_with_project_json, script_errors,
};
pub(crate) use analysis::{recover_script, Section};
use analysis::{Analysis, LineKind};
pub use guard_migration::legacy_guard_edits;

#[derive(Debug)]
struct SourceLine<'a> {
    number: u32,
    indent: u32,
    text: Cow<'a, str>,
    prefix: u32,
    raw_span_ends: RawSpanEnds,
}
impl SourceLine<'_> {
    fn locate(&self, offset: u32) -> (u32, u32) {
        for &(end, line, col) in self.raw_span_ends.iter().rev() {
            if offset >= end {
                return (line, col + offset - end);
            }
        }
        (self.number, offset + 1)
    }
    fn locate_tags(&self, tags: &mut [Tag], suffix: &str) {
        if tags.is_empty() {
            return;
        }
        debug_assert!(self.text.ends_with(suffix));
        let offset = self.prefix + utf16_len(&self.text[..self.text.len() - suffix.len()]);
        for tag in tags {
            let (l, c) = self.locate(offset + tag.source_range.1 - 1);
            let (el, ec) = self.locate(offset + tag.source_range.3 - 2);
            tag.source_range = (l, c, el, ec + 1);
        }
    }
    fn tag_error(&self, suffix: &str, error: text::TagError) -> SyntaxError {
        let offset = self.prefix + utf16_len(&self.text[..self.text.len() - suffix.len()]);
        let (line, column) = self.locate(offset + error.column - 1);
        SyntaxError::new(error.message, line, column)
    }
    fn tags(&self, suffix: &str, file: &mut Script) -> Result<Vec<TagId>, SyntaxError> {
        let mut tags = text::parse_tags(suffix).map_err(|e| self.tag_error(suffix, e))?;
        self.locate_tags(&mut tags, suffix);
        Ok(tags.into_iter().map(|t| file.add_tag(t)).collect())
    }
    fn value_offset(&self, value: &str) -> u32 {
        let offset = value.as_ptr() as usize - self.text.as_ptr() as usize;
        self.prefix + utf16_len(&self.text[..offset])
    }
    fn trailing<'a>(
        &self,
        content: &'a str,
        file: &mut Script,
        target: &mut Vec<TagId>,
    ) -> Result<&'a str, SyntaxError> {
        if let Some((clean, mut tags)) =
            text::trailing_tags(content).map_err(|e| self.tag_error(content, e))?
        {
            self.locate_tags(&mut tags, content);
            target.extend(tags.into_iter().map(|t| file.add_tag(t)));
            Ok(clean)
        } else {
            Ok(content)
        }
    }
}
fn locale_code(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}
pub(crate) fn section_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| matches!(c, '_' | '-') || section_name_character(c))
}

fn section_label(s: &str) -> Option<&str> {
    Some(s.strip_prefix("===")?.strip_suffix("===")?.trim())
}
// ^@?(defaultLang|primaryLang|secondaryLang)\s*[:=]\s*(.*)$
fn language(s: &str) -> Option<(&str, &str)> {
    let s = s.strip_prefix('@').unwrap_or(s);
    let first = *s.as_bytes().first()?;
    if first.is_ascii() && !matches!(first, b'd' | b'D' | b'p' | b'P' | b's' | b'S') {
        return None;
    }
    let index = s.find([':', '='])?;
    let name = s[..index].trim_end();
    ["defaultLang", "primaryLang", "secondaryLang"]
        .iter()
        .any(|n| eq_regex_ci(n, name))
        .then_some((name, s[index + 1..].trim_start()))
}
// ^@tagCheck\s*:\s*(.*)$
fn tag_check(s: &str) -> Option<&str> {
    if !s.starts_with('@') {
        return None;
    }
    let (k, v) = s.split_once(':')?;
    eq_regex_ci(k.trim_end(), "@tagCheck").then_some(v.trim_start())
}
// ^@([a-zA-Z0-9_\-]+)\s*[:：]\s*(.*)$
// option variant has identical pattern.
fn variant(s: &str) -> Option<(&str, &str)> {
    let s = s.strip_prefix('@')?;
    let i = s.find([':', '：'])?;
    let k = s[..i].trim_end();
    locale_code(k).then_some((k, s[i + s[i..].chars().next()?.len_utf8()..].trim_start()))
}
// ^([\*\+])\s*(.*)$
fn item_content(s: &str) -> Option<(char, &str, usize)> {
    let marker = s.chars().next()?;
    if !matches!(marker, '*' | '+') {
        return None;
    }
    let content = s[1..].trim_start();
    Some((marker, content, s.len() - content.len()))
}
// ^\?\s*\{([^\{\}]+)\}\s*(.*)$
pub(crate) fn legacy_guard(s: &str) -> Option<(&str, &str, usize)> {
    let rest = s.strip_prefix('?')?.trim_start().strip_prefix('{')?;
    let index = rest.find(['{', '}'])?;
    if index == 0 || !rest[index..].starts_with('}') {
        return None;
    }
    Some((
        &rest[..index],
        rest[index + 1..].trim_start(),
        s.len() - rest.len(),
    ))
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum ConditionalHeader {
    If,
    Elif,
    Else,
}

fn conditional_header(text: &str) -> Option<(ConditionalHeader, &str)> {
    let header = text.strip_prefix('#')?.trim_start();
    let end = header
        .find(|ch: char| ch.is_whitespace() || matches!(ch, '.' | ':'))
        .unwrap_or(header.len());
    let name = &header[..end];
    let kind = if eq_ci(name, "if") {
        ConditionalHeader::If
    } else if eq_ci(name, "elif") {
        ConditionalHeader::Elif
    } else if eq_ci(name, "else") {
        ConditionalHeader::Else
    } else {
        return None;
    };
    Some((kind, header[end..].trim_start()))
}

fn directive_parts(text: &str) -> (&str, &str) {
    let rest = text[1..].trim_start();
    if let Some(i) = rest.find('.').or_else(|| rest.find(' ')) {
        (rest[..i].trim(), &rest[i..])
    } else {
        (rest.trim(), "")
    }
}

fn has_conditional_options<'a>(lines: impl Iterator<Item = &'a SourceLine<'a>>) -> bool {
    let mut skip_indent = None;
    for line in lines {
        if skip_indent.is_some_and(|indent| line.indent > indent) {
            continue;
        }
        if item_content(&line.text).is_some() {
            return true;
        }
        skip_indent = conditional_header(&line.text)
            .is_none()
            .then_some(line.indent);
    }
    false
}

const LEGACY_GUARD_MESSAGE: &str =
    "Legacy guard syntax is no longer supported. Wrap the statement in an indented #if block.";

fn is_legacy_guard(text: &str) -> bool {
    text.strip_prefix('?')
        .is_some_and(|rest| rest.trim_start().starts_with('{'))
}

fn reject_legacy_guard(line: &SourceLine, text: &str) -> Result<(), SyntaxError> {
    if is_legacy_guard(text) {
        let offset = line.text.len() - text.len();
        return Err(SyntaxError::new(
            LEGACY_GUARD_MESSAGE,
            line.number,
            line.prefix + utf16_len(&line.text[..offset]) + 1,
        ));
    }
    Ok(())
}

// ^@speaker(?:\s+([a-zA-Z0-9_\-]+))?\s*[:：]\s*(.*)$
fn speaker_decl(s: &str) -> Option<(Option<&str>, &str)> {
    let s = s.strip_prefix("@speaker")?;
    let i = s.find([':', '：'])?;
    let raw = &s[..i];
    let id = raw.trim();
    let value = s[i + s[i..].chars().next()?.len_utf8()..].trim_start();
    if id.is_empty() {
        Some((None, value))
    } else if raw.starts_with(is_ws) && locale_code(id) {
        Some((Some(id), value))
    } else {
        None
    }
}
// ^#\s*(parallel|lane)(?=$|[^a-zA-Z0-9_\-])
fn legacy_header(s: &str) -> bool {
    let Some(rest) = s.strip_prefix('#') else {
        return false;
    };
    let rest = rest.trim_start();
    ["parallel", "lane"].iter().any(|name| {
        rest.get(..name.len())
            .is_some_and(|prefix| eq_regex_ci(prefix, name))
            && rest[name.len()..]
                .chars()
                .next()
                .is_none_or(|c| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-')))
    })
}
fn parse_language<const RECOVER: bool>(
    line: &SourceLine,
    settings: &mut SectionLanguages,
    analysis: Option<&mut Analysis>,
) -> Result<bool, SyntaxError> {
    let Some((name, value)) = language(&line.text) else {
        return Ok(false);
    };
    if !locale_code(value) {
        return Err(SyntaxError::new(
            format!("@{name} requires a locale code."),
            line.number,
            line.prefix + 1,
        ));
    }
    if eq_ci(value, "off") && !eq_ci(name, "secondaryLang") {
        return Err(SyntaxError::new(
            format!("@{name} requires a locale code; only @secondaryLang accepts 'off'."),
            line.number,
            line.prefix + 1,
        ));
    }
    let (name, setting) = if eq_ci(name, "defaultLang") {
        ("defaultLang", &mut settings.default_language)
    } else if eq_ci(name, "primaryLang") {
        ("primaryLang", &mut settings.primary_language)
    } else {
        ("secondaryLang", &mut settings.secondary_language)
    };
    let value = setting.insert(normalize_locale(value));
    if let Some(analysis) = analysis.filter(|_| RECOVER) {
        analysis.language(line.number, name, value);
    }
    Ok(true)
}
fn reject_language(line: &SourceLine, s: &str) -> Result<(), SyntaxError> {
    if let Some((name, _)) = language(s) {
        let idx = line.text.find(s).unwrap_or(0);
        return Err(SyntaxError::new(
            format!(
                "@{name} may only appear at the start of the file or at the start of a section."
            ),
            line.number,
            line.prefix + utf16_len(&line.text[..idx]) + 1,
        ));
    }
    Ok(())
}
fn unquote(s: &str) -> &str {
    let s = s.trim();
    if s.len() >= 2
        && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')))
    {
        s[1..s.len() - 1].trim()
    } else {
        s
    }
}
fn split_lines(source: &str) -> Vec<&str> {
    // A rough density hint keeps this temporary vector bounded even for a
    // single very long physical line.
    let mut result = Vec::with_capacity((source.len() / 32).min(32_768));
    let mut start = 0;
    let bytes = source.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\r' || bytes[i] == b'\n' {
            result.push(&source[start..i]);
            if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                i += 1;
            }
            start = i + 1;
        }
        i += 1;
    }
    if start < source.len() {
        result.push(&source[start..]);
    }
    result
}
fn preprocess_recovering<'a, const RECOVER: bool>(
    source: &'a str,
    raw_text: &mut RawText<'a>,
    mut analysis: Option<&mut Analysis>,
) -> (Vec<SourceLine<'a>>, Option<SyntaxError>) {
    let mut physical_lines = split_lines(source);
    if let Some(first) = physical_lines.first_mut() {
        *first = first.strip_prefix('\u{feff}').unwrap_or(first);
    }
    if let Some(analysis) = analysis
        .as_deref_mut()
        .filter(|analysis| RECOVER && analysis.full)
    {
        analysis
            .lines
            .resize(physical_lines.len(), LineKind::Unknown);
    }
    let mut result = Vec::with_capacity(physical_lines.len().min(32_768));
    let mut physical = 0;
    let mut in_header = true;
    let has_fences = source.contains("'''");
    let has_comments = source.contains("//");
    while physical < physical_lines.len() {
        let line = physical_lines[physical];
        let line_number = physical as u32 + 1;
        let head = line.trim_start();
        let tag_meta = in_header && tag_check(head).is_some();
        let may_protect = has_fences && line.contains("'''") && !tag_meta && {
            let head = legacy_guard(head).map_or(head, |(_, body, _)| body);
            !["#", ".", "->", "=>", "==="]
                .iter()
                .any(|p| head.starts_with(p))
                && language(head).is_none()
        };
        let (uncommented, raw_span_ends) = if may_protect {
            match raw_text.protect_line(line, &physical_lines, &mut physical) {
                Ok(protected) => protected,
                Err(error) => return (result, Some(error)),
            }
        } else if has_comments {
            (Cow::Borrowed(text::strip_comment(line)), vec![])
        } else {
            (Cow::Borrowed(line), vec![])
        };
        physical += 1;
        let trimmed = uncommented.trim_start();
        if let Some(analysis) = analysis
            .as_deref_mut()
            .filter(|analysis| RECOVER && analysis.full)
        {
            analysis.lines[line_number as usize..physical].fill(LineKind::RawContinuation);
            if trimmed.is_empty() {
                analysis.lines[line_number as usize - 1] = if head.starts_with("//") {
                    LineKind::Header
                } else {
                    LineKind::Blank
                };
            }
        }
        if trimmed.is_empty() {
            continue;
        }
        let indent = line
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t'))
            .map(|c| if c == '\t' { 2 } else { 1 })
            .sum();
        in_header = in_header && (tag_meta || language(trimmed).is_some());
        let prefix = utf16_len(&uncommented[..uncommented.len() - trimmed.len()]);
        let text = match uncommented {
            Cow::Borrowed(line) => Cow::Borrowed(line[line.len() - trimmed.len()..].trim_end()),
            Cow::Owned(_) => Cow::Owned(trimmed.trim_end().into()),
        };
        result.push(SourceLine {
            number: line_number,
            indent,
            text,
            prefix,
            raw_span_ends,
        });
    }
    (result, None)
}
pub fn parse(source: &str) -> Result<Script, SyntaxError> {
    parse_for_session(source).map(|(script, _)| script)
}

pub(crate) fn parse_for_session(source: &str) -> Result<(Script, SectionIndex), SyntaxError> {
    parse_session::<false>(source, None)
}

#[derive(Default)]
pub(crate) struct ProjectHeader {
    pub script: Script,
    pub entry: Option<String>,
    pub entry_line: u32,
    pub title: Vec<(String, String)>,
}

fn project_declaration<'a>(s: &'a str, name: &str) -> Option<&'a str> {
    let rest = s.strip_prefix('@')?;
    let i = rest.find([':', '：'])?;
    eq_regex_ci(rest[..i].trim_end(), name)
        .then_some(rest[i + rest[i..].chars().next()?.len_utf8()..].trim_start())
}

pub(crate) fn parse_project_header(source: &str) -> Result<ProjectHeader, SyntaxError> {
    let mut raw_text = RawText::new(source);
    let (lines, error) = preprocess_recovering::<false>(source, &mut raw_text, None);
    if let Some(error) = error {
        return Err(error);
    }
    let original = split_lines(source);
    let mut speaker_lines = vec![""; original.len()];
    let mut header = ProjectHeader::default();
    let mut languages = SectionLanguages::default();
    let mut tag_check_disabled = false;
    let mut in_speaker = false;
    for line in &lines {
        let index = line.number as usize - 1;
        let text = line.text.as_ref();
        let invalid = |message| SyntaxError::new(message, line.number, line.prefix + 1);
        if line.indent != 0 {
            if !in_speaker || !text.starts_with('.') {
                return Err(invalid(
                    "Only @speaker decorators may be indented in _project.ktr.",
                ));
            }
            speaker_lines[index] = original[index];
            continue;
        }
        in_speaker = text.starts_with("@speaker");
        if in_speaker {
            speaker_lines[index] = original[index];
        } else if parse_language::<false>(line, &mut languages, None)? {
            continue;
        } else if let Some(value) = tag_check(text) {
            if !eq_ci(value, "off") {
                return Err(invalid("@tagCheck only supports 'off'."));
            }
            tag_check_disabled = true;
        } else if let Some(value) = project_declaration(text, "entry") {
            let value = value.trim();
            if value.is_empty() || header.entry.is_some() {
                return Err(invalid(
                    "@entry requires a single project-relative .ktr target.",
                ));
            }
            header.entry = Some(value.into());
            header.entry_line = line.number;
        } else if project_declaration(text, "title").is_some() {
            if !header.title.is_empty() {
                return Err(invalid("Only one @title declaration is allowed."));
            }
            let raw = original[index].trim_start_matches(['\u{feff}', ' ', '\t']);
            let title = project_declaration(raw, "title").unwrap_or_default();
            let (mut script, _) = parse_for_session(&format!("@speaker projectTitle:{title}"))
                .map_err(|mut error| {
                    error.line = line.number;
                    error.params.line = Some(line.number);
                    if error.message.contains("speaker") || error.message.contains("Speaker") {
                        error.column = line.prefix + 1;
                        error.message = format!(
                            "Invalid @title declaration '{text}'. Expected format: '@title: lang=\"...\" | ...'"
                        );
                    }
                    error
                })?;
            header.title = script
                .speakers
                .pop()
                .expect("parsed project title")
                .display_names;
        } else {
            return Err(invalid(
                "Only project declarations are allowed in _project.ktr.",
            ));
        }
    }
    let (mut script, _) = parse_for_session(&speaker_lines.join("\n"))?;
    script.default_lang = languages.default_language.clone();
    script.blocks[0].declared_languages = languages;
    script.tag_check_disabled = tag_check_disabled;
    header.script = script;
    Ok(header)
}

pub(crate) fn parse_for_project_session(
    source: &str,
    project: &ProjectContext,
) -> Result<(Script, SectionIndex), SyntaxError> {
    parse_session::<true>(source, Some(project))
}

fn parse_session<const PROJECT: bool>(
    source: &str,
    project: Option<&ProjectContext>,
) -> Result<(Script, SectionIndex), SyntaxError> {
    let (mut script, sections) =
        parse_document::<false, PROJECT>(source, None, None, None, None, project)?;
    script.set_source_text(source);
    Ok((script, sections))
}

// Diagnostics reuse the index and only need the bound AST. The public parser
// also attaches the source fingerprint used to identify saved sessions.
pub(crate) fn parse_with_index(source: &str) -> Result<(Script, SectionIndex), SyntaxError> {
    parse_document::<false, false>(source, None, None, None, None, None)
}

#[cfg_attr(not(feature = "incremental-lint"), allow(dead_code))]
pub(crate) struct DialogueRange {
    pub(crate) step: StepId,
    pub(crate) first: u32,
    pub(crate) last: u32,
}

#[derive(Default)]
pub(crate) struct LintRecovery {
    pub(crate) legacy_text_edits: Vec<SourceEdit>,
    pub(crate) legacy_guard_diagnostics: Vec<Diagnostic>,
    first_error: Option<SyntaxError>,
}

fn lint_legacy_guards(
    source: &str,
    lines: &mut Vec<SourceLine<'_>>,
    fence_error: Option<&SyntaxError>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if !source.contains('?') || !source.contains('{') {
        return;
    }
    let mut edits = guard_migration::legacy_guard_edits_for_lines(source, lines, fence_error)
        .into_iter()
        .peekable();
    lines.retain_mut(|line| {
        let start = item_content(&line.text).map_or(0, |(_, _, offset)| offset);
        let guard = &line.text[start..];
        if !is_legacy_guard(guard) {
            return true;
        }
        let column = line.prefix + utf16_len(&line.text[..start]) + 1;
        let mut diagnostic = Diagnostic::new(
            Severity::Error,
            "KTR_E015",
            LEGACY_GUARD_MESSAGE,
            line.number,
            column,
        )
        .with_end(line.number, column + 1);
        if edits.peek().is_some_and(|edit| edit.line == line.number) {
            diagnostic = diagnostic.with_fix(edits.next().expect("guard edit"));
        }
        diagnostics.push(diagnostic);
        let Some((_, tail, _)) = legacy_guard(guard) else {
            return false;
        };
        // Parse guarded text during lint so its other legacy syntax can still
        // be diagnosed. Keep all edit and diagnostic columns in the original source.
        let end = line.text.len() - tail.len();
        let width = utf16_len(&line.text[start..end]);
        if start == 0 && (tail.starts_with("->") || tail.starts_with("=>")) {
            // Guarded arrows were narration in the old grammar.
            line.prefix += width - 2;
            line.text = Cow::Owned(format!(": {tail}"));
        } else if start == 0 {
            line.prefix += width;
            match &mut line.text {
                Cow::Borrowed(text) => *text = &text[end..],
                Cow::Owned(text) => {
                    text.drain(..end);
                }
            }
        } else {
            line.text
                .to_mut()
                .replace_range(start..end, &" ".repeat(width as usize));
        }
        true
    });
}

pub(crate) fn parse_lint_document(
    source: &str,
    dialogues: Option<&mut Vec<DialogueRange>>,
    recovery: &mut LintRecovery,
) -> Result<(Script, SectionIndex), SyntaxError> {
    parse_document::<false, false>(source, dialogues, Some(recovery), None, None, None)
}

// Specialize the runtime path so Reader builds do not link editor recovery
// or cross-file project handling through the shared parser.
fn parse_document<const RECOVER: bool, const PROJECT: bool>(
    source: &str,
    dialogues: Option<&mut Vec<DialogueRange>>,
    mut lint: Option<&mut LintRecovery>,
    mut analysis: Option<&mut Analysis>,
    errors: Option<&mut Vec<SyntaxError>>,
    project: Option<&ProjectContext>,
) -> Result<(Script, SectionIndex), SyntaxError> {
    let mut raw_text = RawText::new(source);
    let (mut lines, mut preprocessing_error) =
        preprocess_recovering::<RECOVER>(source, &mut raw_text, analysis.as_deref_mut());
    if !RECOVER {
        if let Some(lint) = lint.as_deref_mut() {
            lint_legacy_guards(
                source,
                &mut lines,
                preprocessing_error.as_ref(),
                &mut lint.legacy_guard_diagnostics,
            );
            lint.first_error = preprocessing_error.take();
        } else if let Some(error) = preprocessing_error.take() {
            return Err(error);
        }
    }
    let mut file = Script::default();
    reserve_arenas(&mut file, &lines);
    let mut sections = SectionIndex::new(&file);
    sections.reserve(file.blocks.capacity() - file.blocks.len());
    let mut p = Parser::<RECOVER> {
        sections,
        file,
        speaker_aliases: HashMap::new(),
        lines: &lines,
        index: 0,
        raw_text,
        dialogues,
        lint,
        analysis,
        errors,
        invalid_section: None,
    };
    let record_project_spans = PROJECT && project.is_some_and(|p| p.bundle_defaults().is_some());
    let mut result = loop {
        let start = p.index;
        let Err(error) = p.run(record_project_spans) else {
            break Ok(());
        };
        let Some(lint) = p.lint.as_deref_mut().filter(|_| !RECOVER) else {
            break Err(error);
        };
        // The parser may have consumed the failing statement's header.
        // Keep any next statement it has already reached for the next pass.
        while p
            .lines
            .get(p.index)
            .is_some_and(|line| line.number <= error.line)
        {
            p.index += 1;
        }
        p.index = p.index.max(start + 1);
        lint.first_error.get_or_insert(error);
    };
    if let Some(error) = p
        .lint
        .as_deref_mut()
        .and_then(|lint| lint.first_error.take())
    {
        result = Err(error);
    }
    p.end_analysis_section();
    if let Some(analysis) = p.analysis.as_deref_mut().filter(|_| RECOVER) {
        if analysis.sections_only {
            return Ok((p.file, p.sections));
        }
        analysis.read_ast(&p.file);
        analysis.complete = result.is_ok() && preprocessing_error.is_none();
    }
    if let Err(error) = result {
        return Err(earlier_error(p.invalid_section, error));
    }
    let mut f = p.file;
    if let Some(project) = project
        .filter(|project| PROJECT && (!project.is_empty() || project.bundle_defaults().is_some()))
    {
        let mut project_errors = project.bind_shared_speakers(
            &mut f,
            p.analysis
                .as_deref_mut()
                .map(|analysis| &mut analysis.shared_speakers),
        );
        if let Some(errors) = p.errors.as_deref_mut().filter(|_| RECOVER) {
            errors.append(&mut project_errors);
        } else if let Some(error) = project_errors.into_iter().next() {
            return Err(error);
        }
    }
    if let Some(errors) = p.errors.filter(|_| RECOVER) {
        f.bind_for_analysis();
        if let Some(error) = preprocessing_error {
            if let Some(analysis) = p.analysis {
                analysis.through(error.line);
            }
            errors.push(error);
        }
        if let Err(error) = crate::validator::validate_with_project::<true>(
            &mut f,
            &p.sections,
            Some(errors),
            project,
        ) {
            errors.push(error);
        }
    } else {
        f.bind();
        let validated = if PROJECT {
            crate::validator::validate_with_project::<false>(&mut f, &p.sections, None, project)
        } else {
            crate::validator::validate(&mut f, &p.sections)
        };
        if let Err(error) = validated {
            return Err(earlier_error(p.invalid_section, error));
        }
        if let Some(error) = p.invalid_section {
            return Err(error);
        }
        f.bind_auto();
    }
    Ok((f, p.sections))
}

fn earlier_error(pending: Option<SyntaxError>, error: SyntaxError) -> SyntaxError {
    pending
        .filter(|pending| error.line == 0 || pending.line <= error.line)
        .unwrap_or(error)
}

fn reserve_arenas(file: &mut Script, lines: &[SourceLine<'_>]) {
    if lines.len() < 128 {
        return;
    }
    // Each anchor usually contributes one arena object. These are hints:
    // quoted dots, translations, shorthand and raw text still use the parser.
    let (mut blocks, mut steps, mut items, mut tags) = (0, 0, 0, 0);
    for line in lines {
        let text = line.text.as_ref();
        match text.as_bytes().first() {
            Some(b'=') if text.starts_with("===") => blocks += 1,
            Some(b'+' | b'*') => items += 1,
            Some(b'@' | b'.') | None => {}
            _ => steps += 1,
        }
        tags += usize::from(text.as_bytes().contains(&b'.'));
    }
    file.blocks.reserve_exact(blocks.min(32_768));
    file.steps.reserve_exact(steps.min(32_768));
    file.items.reserve_exact(items.min(32_768));
    file.tags.reserve_exact(tags.min(32_768));
}

fn register_speaker(
    file: &mut Script,
    speaker_aliases: &mut HashMap<String, SpeakerId>,
    speaker: Speaker,
    line: u32,
) -> Result<(), SyntaxError> {
    for alias in &speaker.aliases {
        if let Some(&existing) = speaker_aliases.get(alias.as_str()) {
            return Err(SyntaxError::new(
                format!(
                    "Speaker alias '{alias}' is already defined at line {}, duplicate or re-declaration at line {} is forbidden.",
                    file[existing].line_number, line
                ),
                line,
                1,
            ));
        }
    }
    let id = SpeakerId(file.speakers.len() as u32);
    for alias in &speaker.aliases {
        speaker_aliases.entry(alias.clone()).or_insert(id);
        file.speakers_by_alias.push((alias.clone(), id));
    }
    file.add_speaker(speaker);
    Ok(())
}

struct Parser<'a, const RECOVER: bool> {
    file: Script,
    speaker_aliases: HashMap<String, SpeakerId>,
    sections: SectionIndex,
    lines: &'a [SourceLine<'a>],
    index: usize,
    raw_text: RawText<'a>,
    dialogues: Option<&'a mut Vec<DialogueRange>>,
    lint: Option<&'a mut LintRecovery>,
    analysis: Option<&'a mut Analysis>,
    errors: Option<&'a mut Vec<SyntaxError>>,
    invalid_section: Option<SyntaxError>,
}

struct ParseCheckpoint {
    steps: usize,
    items: usize,
    tags: usize,
    speakers: usize,
    aliases: usize,
    localized: bool,
}

impl<const RECOVER: bool> Parser<'_, RECOVER> {
    fn kind(&mut self, line: u32, kind: LineKind) {
        if let Some(analysis) = self.analysis.as_deref_mut().filter(|_| RECOVER) {
            analysis.kind(line, kind);
        }
    }

    fn previous_source_line(&self) -> Option<u32> {
        let last = self.lines.get(self.index.checked_sub(1)?)?;
        Some(
            last.raw_span_ends
                .last()
                .map_or(last.number, |&(_, line, _)| line),
        )
    }

    fn end_analysis_section(&mut self) {
        if RECOVER {
            let end = self.previous_source_line();
            if let (Some(analysis), Some(end)) = (self.analysis.as_deref_mut(), end) {
                analysis.end_section(end);
            }
        }
    }

    fn end_project_section(&mut self, block: BlockId) {
        if let Some(end) = self.previous_source_line() {
            self.file[block].end_line_number = end;
        }
    }

    fn report(&mut self, error: SyntaxError) -> Result<(), SyntaxError> {
        if let Some(errors) = self.errors.as_deref_mut().filter(|_| RECOVER) {
            errors.push(error);
            return Ok(());
        }
        Err(error)
    }

    fn parse_unit<T>(
        &mut self,
        parse: impl FnOnce(&mut Self) -> Result<T, SyntaxError>,
    ) -> Result<Option<T>, SyntaxError> {
        if !RECOVER {
            return parse(self).map(Some);
        }
        let start = self.index;
        let checkpoint = ParseCheckpoint {
            steps: self.file.steps.len(),
            items: self.file.items.len(),
            tags: self.file.tags.len(),
            speakers: self.file.speakers.len(),
            aliases: self.file.speakers_by_alias.len(),
            localized: self.file.has_localization,
        };
        match parse(self) {
            Ok(value) => Ok(Some(value)),
            Err(error) => {
                self.report(error)?;
                self.file.steps.truncate(checkpoint.steps);
                self.file.items.truncate(checkpoint.items);
                self.file.tags.truncate(checkpoint.tags);
                self.file.speakers.truncate(checkpoint.speakers);
                if self.file.speakers_by_alias.len() > checkpoint.aliases {
                    self.file.speakers_by_alias.truncate(checkpoint.aliases);
                    self.speaker_aliases = self.file.speaker_alias_map();
                }
                self.file.has_localization = checkpoint.localized;
                self.skip_subtree(start);
                Ok(None)
            }
        }
    }

    fn skip_subtree(&mut self, start: usize) {
        let indent = self.lines[start].indent;
        self.index = self.index.max(start + 1);
        while self
            .lines
            .get(self.index)
            .is_some_and(|child| child.indent > indent)
        {
            self.index += 1;
        }
    }

    fn localized_segments(
        &mut self,
        line: &SourceLine,
        value: &str,
        legacy_markup: bool,
    ) -> Result<(String, Option<Vec<TextSegment>>), SyntaxError> {
        if let Some(lint) = self.lint.as_deref_mut().filter(|_| legacy_markup) {
            crate::linter::legacy_text::append_edits(
                value,
                &self.raw_text,
                |offset| line.locate(line.value_offset(value) + utf16_len(&value[..offset])),
                &mut lint.legacy_text_edits,
            );
        }
        let result = self.raw_text.segments(
            value,
            |offset| line.locate(line.value_offset(value) + offset),
            &mut self.file,
        );
        match (result, self.lint.as_deref_mut().filter(|_| !RECOVER)) {
            (Err(error), Some(lint)) => {
                lint.first_error.get_or_insert(error);
                Ok((value.into(), None))
            }
            (result, _) => result,
        }
    }
    fn run(&mut self, record_project_spans: bool) -> Result<(), SyntaxError> {
        while let Some(line) = self.lines.get(self.index) {
            let language = parse_language::<RECOVER>(
                line,
                &mut self.file.blocks[0].declared_languages,
                self.analysis.as_deref_mut(),
            );
            let recognized = match language {
                Ok(value) => value,
                Err(error) => {
                    self.report(error)?;
                    self.index += 1;
                    continue;
                }
            };
            if !recognized {
                let Some(value) = tag_check(&line.text) else {
                    break;
                };
                if !eq_ci(value, "off") {
                    self.report(SyntaxError::new(
                        "@tagCheck only supports 'off'.",
                        line.number,
                        line.indent + 1,
                    ))?;
                    self.index += 1;
                    continue;
                }
                self.kind(line.number, LineKind::Header);
                self.file.tag_check_disabled = true;
            }
            self.index += 1;
        }
        let mut block = BlockId(0);
        let mut section_indent = 0;
        while let Some(line) = self.lines.get(self.index) {
            if block.0 != 0 && line.indent <= section_indent {
                self.end_analysis_section();
                if record_project_spans {
                    self.end_project_section(block);
                }
                block = BlockId(0);
            }
            if line.text.starts_with("@speaker") {
                self.parse_unit(Self::parse_speaker)?;
                continue;
            }
            if let Some(label) = section_label(&line.text) {
                let num = line.number;
                self.end_analysis_section();
                if record_project_spans && block.0 != 0 {
                    self.end_project_section(block);
                }
                if let Some(analysis) = self.analysis.as_deref_mut().filter(|_| RECOVER) {
                    analysis.start_section(label, num);
                }
                let valid = if eq_ci(label, "root") {
                    self.report(
                        SyntaxError::new(
                            format!(
                            "Section label 'root' is reserved for the root block (at line {num})."
                        ),
                            num,
                            1,
                        )
                        .with_details(
                            crate::DiagnosticCode::InvalidSectionName,
                            crate::DiagnosticParams {
                                target: Some(label.into()),
                                action: Some(crate::DiagnosticAction::Reserved),
                                ..Default::default()
                            },
                        ),
                    )?;
                    false
                } else if !section_name(label) {
                    let error = SyntaxError::new(
                        format!("Invalid section name '{label}'."),
                        num,
                        line.prefix + 1,
                    )
                    .with_details(
                        crate::DiagnosticCode::InvalidSectionName,
                        crate::DiagnosticParams {
                            target: Some(label.into()),
                            ..Default::default()
                        },
                    );
                    if let Some(errors) = self.errors.as_deref_mut().filter(|_| RECOVER) {
                        errors.push(error);
                    } else {
                        // Preserve an earlier invalid reference in the single-error API.
                        self.invalid_section.get_or_insert(error);
                    }
                    false
                } else {
                    true
                };
                block = self.file.add_block(Block::new(label.into(), num, false));
                if let Some(old) = valid.then(|| self.sections.insert(label, block)).flatten() {
                    let first_line = self.file[old].start_line_number;
                    self.report(SyntaxError::new(
                        format!(
                            "Duplicate section '=== {label} ===' at line {num}. A section with this name is already defined at line {first_line}."
                        ),
                        num,
                        1,
                    )
                    .with_details(
                        crate::DiagnosticCode::DuplicateSection,
                        crate::DiagnosticParams {
                            target: Some(label.into()),
                            related_line: Some(first_line),
                            ..Default::default()
                        },
                    ))?;
                }
                section_indent = line.indent;
                self.index += 1;
                while let Some(next) = self.lines.get(self.index) {
                    if next.indent <= section_indent {
                        break;
                    }
                    match parse_language::<RECOVER>(
                        next,
                        &mut self.file[block].declared_languages,
                        self.analysis.as_deref_mut(),
                    ) {
                        Ok(true) => {}
                        Ok(false) => break,
                        Err(error) => self.report(error)?,
                    }
                    self.index += 1;
                }
                continue;
            }
            let previous = self.file[block].steps.last().copied();
            if let Some(step) = self.parse_step(previous)? {
                self.file[block].steps.push(step);
            }
        }
        if record_project_spans {
            self.end_project_section(block);
            self.end_project_section(BlockId(0));
        }
        let declared = self.file.blocks[0]
            .declared_languages
            .default_language
            .clone();
        self.file.has_explicit_default_lang = declared.is_some();
        self.file.default_lang = declared;
        Ok(())
    }
    fn parse_speaker(&mut self) -> Result<(), SyntaxError> {
        let line = &self.lines[self.index];
        let Some((id, mappings)) = speaker_decl(&line.text) else {
            return Err(SyntaxError::new(
                format!(
                    "Invalid @speaker declaration '{}'. Expected format: '@speaker: zh=\"...\" | en=\"...\"' or '@speaker id: zh=\"...\" | en=\"...\"'",
                    line.text
                ),
                line.number,
                line.indent,
            ));
        };
        let mut speaker = Speaker {
            id: id.map(str::to_owned),
            line_number: line.number,
            default_tags: vec![],
            aliases: id.map_or_else(Vec::new, |id| vec![id.into()]),
            display_names: vec![],
            display_name_segments: vec![],
        };
        let mut remaining = mappings;
        while !remaining.trim().is_empty() {
            let end = text::find_outside_inline(remaining, |c| c == '|').unwrap_or(remaining.len());
            let seg = remaining[..end].trim();
            remaining = remaining.get(end + 1..).unwrap_or_default();
            if seg.is_empty() {
                continue;
            }
            let Some(i) = text::find_outside_inline(seg, |c| matches!(c, '=' | ':')) else {
                return Err(SyntaxError::new(
                    format!(
                        "Invalid speaker mapping segment '{seg}' in line '{}'. Expected format: lang=\"name\" or lang=name",
                        line.text
                    ),
                    line.number,
                    line.indent,
                ));
            };
            let lang = seg[..i].trim();
            let val = unquote(seg[i + 1..].trim());
            let (name, segments) = self.localized_segments(line, val, false)?;
            if lang.is_empty() || name.is_empty() {
                return Err(SyntaxError::new(
                    format!(
                        "Speaker mapping '{seg}' contains empty language or name in line '{}'.",
                        line.text
                    ),
                    line.number,
                    line.indent,
                ));
            }
            let lang = normalize_locale(lang);
            speaker.display_name_segments.retain(|(k, _)| k != &lang);
            if let Some(segments) = segments {
                set_ci(&mut speaker.display_name_segments, lang.clone(), segments);
            }
            if !speaker.aliases.iter().any(|s| s == &name) {
                speaker.aliases.push(name.clone());
            }
            set_ci(&mut speaker.display_names, lang, name);
            self.file.has_localization = true;
        }
        if speaker.display_names.is_empty() {
            return Err(SyntaxError::new(
                format!(
                    "Speaker declaration '{}' must define at least one non-empty localized name.",
                    line.text
                ),
                line.number,
                line.indent + 1,
            ));
        }
        self.index += 1;
        while let Some(child) = self.lines.get(self.index) {
            if child.indent <= line.indent {
                break;
            }
            if let Err(error) = reject_language(child, &child.text) {
                self.report(error)?;
                self.skip_subtree(self.index);
                continue;
            }
            let Some(mut tags) =
                text::strict_tags(&child.text).map_err(|e| child.tag_error(&child.text, e))?
            else {
                self.report(SyntaxError::new(
                    "A speaker default block accepts only decorator lines.",
                    child.number,
                    child.indent + 1,
                ))?;
                self.skip_subtree(self.index);
                continue;
            };
            child.locate_tags(&mut tags, &child.text);
            speaker
                .default_tags
                .extend(tags.into_iter().map(|t| self.file.add_tag(t)));
            self.kind(child.number, LineKind::Attachment);
            self.index += 1;
        }
        if let Some(child) = self.lines.get(self.index) {
            if child.indent == line.indent && child.text.starts_with('.') {
                return Err(SyntaxError::new(
                    "Speaker default decorators must be indented below the declaration.",
                    child.number,
                    child.indent + 1,
                ));
            }
        }
        register_speaker(
            &mut self.file,
            &mut self.speaker_aliases,
            speaker,
            line.number,
        )?;
        self.kind(line.number, LineKind::SpeakerDeclaration);
        Ok(())
    }
    fn parse_step(&mut self, previous: Option<StepId>) -> Result<Option<StepId>, SyntaxError> {
        self.parse_unit(|parser| parser.parse_anchor(previous))
            .map(Option::flatten)
    }
    fn parse_anchor(&mut self, previous: Option<StepId>) -> Result<Option<StepId>, SyntaxError> {
        let line = &self.lines[self.index];
        let text = line.text.as_ref();
        reject_language(line, text)?;
        reject_legacy_guard(line, text)?;
        if legacy_header(text) {
            return Err(SyntaxError::new(
                "Legacy #parallel/#lane syntax is no longer supported. Migrate to #.track(source=..., name=...) and explicit #.awaitTrack(name=...) where completion is required.",
                line.number,
                line.indent + 1,
            ));
        }
        if line.text.starts_with("@speaker") {
            self.parse_speaker()?;
            return Ok(None);
        }
        if line.text.starts_with('.') {
            let Some(prev) = previous else {
                return Err(SyntaxError::new(
                    "Decorator has no preceding anchor in this block.",
                    line.number,
                    line.indent + 1,
                ));
            };
            let tags = line.tags(&line.text, &mut self.file)?;
            self.file[prev].tags.extend(tags);
            self.kind(line.number, LineKind::Attachment);
            self.index += 1;
            return Ok(None);
        }
        if line.text.starts_with("->") || line.text.starts_with("=>") {
            let mut step = flow(&line.text, line.number);
            if let StepKind::Flow { flow_type, .. } = step.kind {
                self.kind(line.number, LineKind::from_flow(flow_type));
            }
            self.index += 1;
            self.following_tags(&mut step, line.indent)?;
            return Ok(Some(self.file.add_step(step)));
        }
        if let Some((kind, _)) = conditional_header(text) {
            return if kind == ConditionalHeader::If {
                self.parse_conditional(None)
            } else {
                Err(Self::orphan_branch(line))
            };
        }
        if text.starts_with('#') {
            return self.parse_directive().map(Some);
        }
        self.parse_text().map(Some)
    }
    fn following_tags(&mut self, step: &mut Step, indent: u32) -> Result<(), SyntaxError> {
        while let Some(line) = self.lines.get(self.index) {
            if line.indent < indent || !line.text.starts_with('.') {
                break;
            }
            step.tags.extend(line.tags(&line.text, &mut self.file)?);
            self.kind(line.number, LineKind::Attachment);
            self.index += 1;
        }
        Ok(())
    }
    fn parse_directive(&mut self) -> Result<StepId, SyntaxError> {
        let line = &self.lines[self.index];
        let (name, suffix) = directive_parts(&line.text);
        let tags = line.tags(suffix, &mut self.file)?;
        self.kind(line.number, LineKind::Command);
        self.index += 1;
        let children = &self.lines[self.index..];
        let mut children = children
            .iter()
            .take_while(|child| child.indent > line.indent)
            .skip_while(|child| child.text.starts_with('.'));
        let has_items = children.next().is_some_and(|child| {
            item_content(&child.text).is_some()
                || (conditional_header(&child.text).is_some()
                    && (eq_ci(name, "choice") || has_conditional_options(children)))
        });
        let kind = if has_items {
            StepKind::Container {
                name: if name.is_empty() {
                    "choice".into()
                } else {
                    name.into()
                },
                items: vec![],
                conditions: vec![],
            }
        } else {
            StepKind::Directive { name: name.into() }
        };
        let mut step = Step::new(kind, line.number);
        step.tags = tags;
        step.source_column = line.prefix + 1;
        if let StepKind::Container {
            items, conditions, ..
        } = &mut step.kind
        {
            while let Some(child) = self.lines.get(self.index) {
                if child.indent <= line.indent {
                    break;
                }
                if child.text.starts_with('.') {
                    step.tags.extend(child.tags(&child.text, &mut self.file)?);
                    self.kind(child.number, LineKind::Attachment);
                    self.index += 1;
                    continue;
                }
                if item_content(&child.text).is_some() {
                    if let Some(item) = self.parse_unit(Self::parse_item)? {
                        items.push(item);
                    }
                } else if let Some((kind, _)) = conditional_header(&child.text) {
                    if kind != ConditionalHeader::If {
                        self.report(Self::orphan_branch(child))?;
                        self.skip_subtree(self.index);
                        continue;
                    }
                    if let Some(condition) = self.parse_conditional(Some(items))? {
                        conditions.push(condition);
                    }
                } else {
                    break;
                }
            }
        } else {
            self.following_tags(&mut step, line.indent)?;
        }
        Ok(self.file.add_step(step))
    }
    fn orphan_branch(line: &SourceLine) -> SyntaxError {
        SyntaxError::new(
            "#elif and #else must follow a #if or #elif branch at the same indentation.",
            line.number,
            line.prefix + 1,
        )
    }
    fn parse_conditional(
        &mut self,
        mut choice_items: Option<&mut Vec<ItemId>>,
    ) -> Result<Option<StepId>, SyntaxError> {
        let first_index = self.index;
        let first = &self.lines[first_index];
        let mut branches = Vec::new();
        while let Some(line) = self.lines.get(self.index) {
            if line.indent != first.indent {
                break;
            }
            let Some((kind, rest)) = conditional_header(&line.text) else {
                break;
            };
            if self.index != first_index && kind == ConditionalHeader::If {
                break;
            }
            let choice_start = choice_items.as_ref().map(|items| items.len());
            match self.parse_unit(|parser| {
                parser.parse_conditional_branch(line, kind, rest, choice_items.as_deref_mut())
            })? {
                Some(branch) => branches.push(branch),
                None => {
                    if let Some((items, start)) = choice_items.as_mut().zip(choice_start) {
                        items.truncate(start);
                    }
                }
            }
            if kind == ConditionalHeader::Else {
                break;
            }
        }
        if branches.is_empty() {
            return Ok(None);
        }
        let mut step = Step::new(StepKind::Conditional { branches }, first.number);
        step.source_column = first.prefix + 1;
        Ok(Some(self.file.add_step(step)))
    }

    fn parse_conditional_branch(
        &mut self,
        line: &SourceLine,
        kind: ConditionalHeader,
        rest: &str,
        mut choice_items: Option<&mut Vec<ItemId>>,
    ) -> Result<ConditionalBranch, SyntaxError> {
        self.kind(line.number, LineKind::Command);
        let (condition, tags) = if kind == ConditionalHeader::Else && rest.starts_with('.') {
            let Some(mut tags) = text::strict_tags(rest).map_err(|e| line.tag_error(rest, e))?
            else {
                return Err(SyntaxError::new(
                    "#else accepts only decorators after the directive name.",
                    line.number,
                    line.prefix + 1,
                ));
            };
            line.locate_tags(&mut tags, rest);
            (
                "",
                tags.into_iter().map(|tag| self.file.add_tag(tag)).collect(),
            )
        } else {
            let mut tags = Vec::new();
            (line.trailing(rest, &mut self.file, &mut tags)?, tags)
        };
        if condition.ends_with(':') || condition.starts_with(':') {
            return Err(SyntaxError::new(
                "#if, #elif and #else do not use a colon.",
                line.number,
                line.prefix + 1,
            ));
        }
        if (kind == ConditionalHeader::Else) != condition.is_empty() {
            return Err(SyntaxError::new(
                if kind == ConditionalHeader::Else {
                    "#else cannot have a condition."
                } else {
                    "#if and #elif require a condition."
                },
                line.number,
                line.prefix + 1,
            ));
        }
        self.index += 1;
        let column = line.prefix + utf16_len(&line.text[..line.text.len() - rest.len()]) + 1;
        let choices_start = choice_items.as_ref().map(|items| items.len());
        let before_errors = self.errors.as_ref().map(|errors| errors.len());
        let mut steps = Vec::new();
        let Some(first_child) = self
            .lines
            .get(self.index)
            .filter(|child| child.indent > line.indent)
        else {
            return Err(SyntaxError::new(
                "A conditional branch requires an indented body.",
                line.number,
                line.prefix + 1,
            ));
        };
        while let Some(child) = self.lines.get(self.index) {
            if child.indent <= line.indent {
                break;
            }
            if child.indent != first_child.indent {
                self.report(SyntaxError::new(
                    "A conditional branch's direct children must use the same indentation.",
                    child.number,
                    child.prefix + 1,
                ))?;
                self.skip_subtree(self.index);
                continue;
            }
            if let Some(items) = choice_items.as_deref_mut() {
                if item_content(&child.text).is_some() {
                    if let Some(item) = self.parse_unit(Self::parse_item)? {
                        items.push(item);
                    }
                } else if let Some((kind, _)) = conditional_header(&child.text) {
                    if kind != ConditionalHeader::If {
                        self.report(Self::orphan_branch(child))?;
                        self.skip_subtree(self.index);
                        continue;
                    }
                    if let Some(condition) = self.parse_conditional(Some(items))? {
                        steps.push(condition);
                    }
                } else {
                    self.report(SyntaxError::new(
                        "A choice conditional branch accepts only options and nested conditional blocks.",
                        child.number,
                        child.prefix + 1,
                    ))?;
                    self.skip_subtree(self.index);
                    continue;
                }
            } else if let Some(step) = self.parse_step(steps.last().copied())? {
                steps.push(step);
            }
        }
        if steps.is_empty()
            && choices_start.is_none()
            && self.errors.as_ref().map(|errors| errors.len()) == before_errors
        {
            return Err(SyntaxError::new(
                "A conditional branch requires an executable statement.",
                line.number,
                line.prefix + 1,
            ));
        }
        Ok(ConditionalBranch {
            expression: (!condition.is_empty()).then(|| condition.into()),
            line_number: line.number,
            column_number: column,
            tags,
            steps,
            choice_range: choices_start.zip(choice_items.as_ref().map(|items| items.len())),
        })
    }
    fn label_variant(
        &mut self,
        item: &mut ContainerItem,
        line: &SourceLine,
        label: &str,
    ) -> Result<(), SyntaxError> {
        if label.starts_with('@') {
            reject_language(line, label)?;
        }
        let (locale, label) = if let Some((l, t)) = variant(label) {
            self.file.has_localization = true;
            (l.trim(), t.trim())
        } else {
            ("", label)
        };
        let (content, segments) = self.localized_segments(line, unquote(label), true)?;
        let locale = normalize_locale(locale);
        set_ci(&mut item.label_variants, locale.clone(), content);
        item.label_variant_segments.retain(|(k, _)| k != &locale);
        if let Some(segments) = segments {
            set_ci(&mut item.label_variant_segments, locale, segments);
        }
        Ok(())
    }
    fn parse_item(&mut self) -> Result<ItemId, SyntaxError> {
        let item_start = self.index;
        let line = &self.lines[self.index];
        let (marker, mut content, _) = item_content(&line.text).expect("item");
        reject_legacy_guard(line, content)?;
        self.kind(line.number, LineKind::Option);
        self.index += 1;
        let mut item = ContainerItem {
            id: format!("option-{}", line.number),
            marker,
            line_number: line.number,
            section: None,
            tags: vec![],
            label_variants: vec![],
            label_variant_segments: vec![],
            inline_steps: vec![],
            target_jump: None,
        };
        while let Some((start, end)) = text::label_bounds(content) {
            if content.starts_with("->") || content.starts_with("=>") {
                break;
            }
            self.label_variant(&mut item, line, content[start + 1..end].trim())?;
            content = content[end + 1..].trim();
        }
        if content.starts_with("->") || content.starts_with("=>") {
            item.target_jump = Some(self.file.add_step(flow(content, line.number)));
        } else if content.starts_with('.') {
            item.tags.extend(line.tags(content, &mut self.file)?);
        }
        let mut in_head = item.target_jump.is_none();
        let mut anchor = if item.target_jump.is_some() {
            line.text.as_ref()
        } else {
            ""
        };
        while let Some(child) = self.lines.get(self.index) {
            if child.indent <= line.indent {
                break;
            }
            if let Err(error) = reject_language(child, &child.text) {
                self.report(error)?;
                self.skip_subtree(self.index);
                continue;
            }
            if item.target_jump.is_some() {
                self.report(SyntaxError::new(
                    format!(
                        "Option line jump shorthand '{}' cannot be combined with an indented branch body at line {}. Either use the inline shorthand without a body, or write the control flow statement inside the indented body.",
                        line.text.trim(),
                        child.number
                    ),
                    child.number,
                    child.indent,
                ))?;
                self.skip_subtree(item_start);
                break;
            }
            if in_head {
                if child.text.starts_with('[') && child.text.ends_with(']') {
                    if self
                        .parse_unit(|parser| {
                            parser.label_variant(
                                &mut item,
                                child,
                                child.text[1..child.text.len() - 1].trim(),
                            )
                        })?
                        .is_some()
                    {
                        self.kind(child.number, LineKind::OptionTranslation);
                        self.index += 1;
                    }
                    continue;
                }
                if child.text.starts_with('.') {
                    item.tags.extend(child.tags(&child.text, &mut self.file)?);
                    self.kind(child.number, LineKind::Attachment);
                    self.index += 1;
                    continue;
                }
                in_head = false;
                anchor = &child.text;
            }
            if child.text.starts_with('[') && child.text.ends_with(']') && child.text.contains('@')
            {
                self.report(SyntaxError::new(
                    format!(
                        "Option text variant '{}' cannot appear after branch execution anchor '{anchor}' at line {}. All option text variants and decorators must appear before the first branch statement.",
                        child.text, child.number
                    ),
                    child.number,
                    child.indent,
                ))?;
                self.skip_subtree(self.index);
                continue;
            }
            if let Some(step) = self.parse_step(item.inline_steps.last().copied())? {
                item.inline_steps.push(step);
            }
        }
        Ok(self.file.add_item(item))
    }
    fn parse_text(&mut self) -> Result<StepId, SyntaxError> {
        let first = self.index;
        let line = &self.lines[self.index];
        let text = line.text.as_ref();
        let (speaker, speaker_segments, content) =
            if let Some(i) = text::find_outside_inline(text, |c| matches!(c, ':' | '：')) {
                let speaker = text[..i].trim();
                let (speaker, segments) = self.localized_segments(line, speaker, false)?;
                (
                    (!speaker.is_empty()).then_some(speaker),
                    segments.unwrap_or_default(),
                    text[i + text[i..].chars().next().unwrap().len_utf8()..].trim(),
                )
            } else {
                (None, vec![], text)
            };
        self.kind(
            line.number,
            if speaker.is_some() {
                LineKind::Dialogue
            } else {
                LineKind::Narration
            },
        );
        let mut variants = vec![];
        let mut variant_segments: Vec<(String, Vec<TextSegment>)> = vec![];
        let mut tags = vec![];
        if !content.is_empty() {
            let content = line.trailing(content, &mut self.file, &mut tags)?;
            let (value, segments) = self.localized_segments(line, content, true)?;
            variants.push(("".into(), value));
            if let Some(segments) = segments {
                variant_segments.push(("".into(), segments));
            }
        }
        self.index += 1;
        while let Some(next) = self.lines.get(self.index) {
            if next.indent <= line.indent {
                break;
            }
            if let Err(error) = reject_language(next, &next.text) {
                self.report(error)?;
                self.skip_subtree(self.index);
                continue;
            }
            if next.text.starts_with('.') {
                tags.extend(next.tags(&next.text, &mut self.file)?);
                self.kind(next.number, LineKind::Attachment);
                self.index += 1;
                continue;
            }
            if let Some((locale, content)) = variant(&next.text) {
                let before_tags = tags.len();
                let parsed = self.parse_unit(|parser| {
                    let content = next.trailing(content.trim(), &mut parser.file, &mut tags)?;
                    parser.localized_segments(next, content, true)
                })?;
                let Some((value, segments)) = parsed else {
                    tags.truncate(before_tags);
                    continue;
                };
                self.file.has_localization = true;
                let locale = normalize_locale(locale);
                set_ci(&mut variants, locale.clone(), value);
                variant_segments.retain(|(key, _)| key != &locale);
                if let Some(s) = segments {
                    set_ci(&mut variant_segments, locale, s);
                }
                self.kind(next.number, LineKind::Translation);
                self.index += 1;
                continue;
            }
            break;
        }
        let mut step = Step::new(
            StepKind::Text {
                speaker,
                speaker_segments,
                text_variants: variants,
                text_variant_segments: variant_segments,
                section: None,
            },
            line.number,
        );
        step.tags = tags;
        step.source_column = line.prefix + 1;
        let step = self.file.add_step(step);
        if let Some(dialogues) = &mut self.dialogues {
            let lines = &self.lines[first..self.index];
            if lines.iter().all(|line| line.raw_span_ends.is_empty()) {
                dialogues.push(DialogueRange {
                    step,
                    first: lines[0].number,
                    last: lines[lines.len() - 1].number,
                });
            }
        }
        Ok(step)
    }
}

// Parse a known complete dialogue group in isolation. Global binding and tag
// validation remain owned by the full document parser; the incremental caller
// compares this raw local result against the same group before the edit.
#[cfg(feature = "incremental-lint")]
pub(crate) fn parse_lint_dialogue(source: &str) -> Option<(Step, Vec<Tag>, bool)> {
    let mut raw_text = RawText::new(source);
    let (lines, error) = preprocess_recovering::<false>(source, &mut raw_text, None);
    if error.is_some() {
        return None;
    }
    let first = lines.first()?;
    if first.number != 1 || section_label(&first.text).is_some() {
        return None;
    }
    let file = Script::default();
    let mut parser = Parser::<false> {
        sections: SectionIndex::new(&file),
        file,
        speaker_aliases: HashMap::new(),
        lines: &lines,
        index: 0,
        raw_text,
        dialogues: None,
        lint: None,
        analysis: None,
        errors: None,
        invalid_section: None,
    };
    parser.parse_step(None).ok()??;
    if parser.index == lines.len() {
        let step = parser.file.steps.pop()?;
        if !matches!(step.kind, StepKind::Text { .. }) {
            return None;
        }
        Some((step, parser.file.tags, parser.file.has_localization))
    } else {
        None
    }
}
fn flow(s: &str, line: u32) -> Step {
    let (flow_type, target_label) = if let Some(dest) = s.strip_prefix("=>") {
        (FlowType::Call, Some(dest.trim().into()))
    } else {
        let dest = s.strip_prefix("->").expect("flow").trim();
        if eq_ci(dest, "return") {
            (FlowType::Return, None)
        } else if eq_ci(dest, "break") {
            (FlowType::Break, None)
        } else if eq_ci(dest, "end") {
            (FlowType::End, None)
        } else {
            (FlowType::Jump, Some(dest.into()))
        }
    };
    Step::new(
        StepKind::Flow {
            flow_type,
            target_label,
        },
        line,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn non_container_directive_keeps_its_ordinary_conditional() {
        let script = parse("#AUTO\n  #if enabled\n    : first").unwrap();
        let root = &script.blocks[0].steps;
        assert_eq!(root.len(), 2);
        assert!(matches!(&script[root[0]].kind, StepKind::Directive { name } if name == "AUTO"));
        let branch = &script[root[1]].conditional_branches()[0];
        assert_eq!(
            script[root[0]].lexical_auto_policy,
            script[branch.steps[0]].lexical_auto_policy
        );
    }

    #[test]
    fn source_fingerprint_normalizes_line_endings() {
        let script = parse(":甲😀\r\n:乙\r:丙\n").unwrap();
        assert_eq!(
            script.source_fingerprint(),
            Some("93d78518d03cb648272f07c0046d0c16e97ff7d6ae5fbde161e8212ccdc6ea66"),
        );
    }

    #[test]
    fn source_fingerprint_is_computed_lazily_on_first_read() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<Script>();

        let mut default_script = Script::default();
        assert!(!default_script.has_computed_source_fingerprint());
        assert_eq!(default_script.source_fingerprint(), None);
        assert!(!default_script.has_computed_source_fingerprint());

        default_script.set_source_fingerprint(Some("precomputed".into()));
        assert!(default_script.has_computed_source_fingerprint());
        assert_eq!(default_script.source_fingerprint(), Some("precomputed"));
        default_script.set_source_fingerprint(None);
        assert_eq!(default_script.source_fingerprint(), None);

        let script = parse(":甲😀\r\n:乙\r:丙\n").unwrap();
        assert!(!script.has_computed_source_fingerprint());

        let cloned_before = script.clone();
        assert!(!cloned_before.has_computed_source_fingerprint());

        let expected = Some("93d78518d03cb648272f07c0046d0c16e97ff7d6ae5fbde161e8212ccdc6ea66");
        assert_eq!(script.source_fingerprint(), expected);
        assert!(script.has_computed_source_fingerprint());
        assert!(!cloned_before.has_computed_source_fingerprint());

        let cloned_after = script.clone();
        assert!(cloned_after.has_computed_source_fingerprint());
        assert_eq!(cloned_after.source_fingerprint(), expected);

        let handle = std::thread::spawn(move || {
            assert_eq!(cloned_before.source_fingerprint(), expected);
            assert!(cloned_before.has_computed_source_fingerprint());
        });
        handle.join().unwrap();
    }

    #[test]
    fn invalid_transfer_precedes_deferred_clock_reference() {
        let error = parse(": gated .at(value=0, clock=\"missing\")\n-> absent\n").unwrap_err();
        assert_eq!(error.line, 2);
        assert!(error.message.contains("Target section '=== absent ==='"));

        let error = parse(": gated .at(value=0, clock=\"missing\")\n").unwrap_err();
        assert_eq!(error.line, 1);
        assert_eq!(
            error.message,
            "Named clock 'missing' has no declaration in this file."
        );
    }

    #[test]
    fn utf16_columns_with_cjk_emoji_and_combining_marks() {
        let parsed = parse("\t:汉😀e\u{301} .foo").unwrap();
        assert_eq!(parsed.tags[0].source_range, (1, 9, 1, 13));
        let parsed = parse("\u{3000}#if 汉😀e\u{301} .foo\n  :content").unwrap();
        let branch = &parsed[parsed.blocks[0].steps[0]].conditional_branches()[0];
        assert_eq!(branch.column_number, 6);
        assert_eq!(branch.expression.as_deref(), Some("汉😀e\u{301}"));
        assert_eq!(parsed[branch.tags[0]].source_range, (1, 12, 1, 16));
        let error = parse(": 汉😀e\u{301} '''text").unwrap_err();
        assert_eq!((error.line, error.column), (1, 9));
    }

    #[test]
    fn raw_fences_preserve_utf16_source_ranges_on_closing_line() {
        let script = parse(": '''\r\n  汉😀\r  ''' .foo").unwrap();
        let tag = &script.tags[0];
        assert_eq!(tag.source_range, (3, 7, 3, 11));
        let StepKind::Text {
            text_variants,
            text_variant_segments,
            ..
        } = &script.steps[0].kind
        else {
            panic!("expected text");
        };
        assert_eq!(text_variants[0].1, "汉😀");
        assert!(matches!(
            text_variant_segments[0].1[0],
            TextSegment::Text {
                is_literal: true,
                ..
            }
        ));
    }

    #[test]
    fn whitespace_and_cr_handling_match_dotnet() {
        let script = parse("@defaultLang\u{a0}:\u{85}en\r:\u{3000}hi\u{2028}\r\n:\tbye\n").unwrap();
        assert_eq!(script.default_lang.as_deref(), Some("en"));
        assert_eq!(script.blocks[0].steps.len(), 2);
        let StepKind::Text { text_variants, .. } = &script.steps[0].kind else {
            panic!("expected text");
        };
        assert_eq!(text_variants[0].1, "hi");
    }

    #[test]
    fn duplicate_speaker_alias_reports_original_line() {
        let source = "\
@speaker hero : en=\"Hero\" | ja=\"勇者\"
@speaker other : en=\"Hero\"
hero: hello
";
        let error = parse(source).unwrap_err();
        assert_eq!(error.line, 2);
        assert_eq!(error.column, 1);
        assert_eq!(
            error.message,
            "Speaker alias 'Hero' is already defined at line 1, duplicate or re-declaration at line 2 is forbidden."
        );
    }

    #[test]
    fn recovery_rollback_clears_rolled_back_speaker_aliases() {
        let source = "\
@speaker hero : en=\"Hero\"
@speaker hero : en=\"Hero\"
hero: hello
";
        let mut raw_text = RawText::new(source);
        let (lines, err) = preprocess_recovering::<true>(source, &mut raw_text, None);
        assert!(err.is_none());
        let file = Script::default();
        let mut errors = Vec::new();
        let mut parser = Parser::<true> {
            sections: SectionIndex::new(&file),
            file,
            speaker_aliases: HashMap::new(),
            lines: &lines,
            index: 0,
            raw_text,
            dialogues: None,
            lint: None,
            analysis: None,
            errors: Some(&mut errors),
            invalid_section: None,
        };

        // Simulate a unit that declares a speaker and then fails before completion.
        let rolled_back = parser
            .parse_unit(|p| {
                p.parse_speaker()?;
                Err::<(), _>(SyntaxError::new("simulated unit failure", 1, 1))
            })
            .unwrap();
        assert!(rolled_back.is_none());
        assert_eq!(parser.errors.as_deref().map(Vec::len), Some(1));
        assert!(parser.file.speakers.is_empty());
        assert!(parser.file.speakers_by_alias.is_empty());
        assert!(parser.speaker_aliases.is_empty());

        // Subsequent declaration with the same aliases must succeed without false duplicate errors.
        parser.parse_speaker().unwrap();
        assert_eq!(parser.file.speakers.len(), 1);
        assert_eq!(parser.speaker_aliases.len(), 2);
        assert!(parser.speaker_aliases.contains_key("hero"));
        assert!(parser.speaker_aliases.contains_key("Hero"));
    }

    #[test]
    fn inherited_default_tags_are_isolated_per_step_mutation() {
        let source = "\
@speaker hero : en=\"Hero\"
  .mood(name=\"calm\")
  .voice(id=\"hero\")
hero: line one
hero: line two
";
        let mut script = parse(source).unwrap();
        assert_eq!(script.speakers.len(), 1);
        let default_tags = script.speakers[0].default_tags.clone();
        assert_eq!(default_tags.len(), 2);

        let first_mood = script.steps[0].tags[0];
        let second_mood = script.steps[1].tags[0];
        let speaker_mood = default_tags[0];
        assert_ne!(first_mood, second_mood);
        assert_ne!(first_mood, speaker_mood);
        assert_ne!(second_mood, speaker_mood);

        // Inherited tags preserve the speaker default's source range.
        assert_eq!(
            script[first_mood].source_range,
            script[speaker_mood].source_range
        );
        assert_eq!(
            script[second_mood].source_range,
            script[speaker_mood].source_range
        );

        // Mutating the first step's inherited tag must not affect the second step or speaker default.
        script[first_mood].name = "edited".into();
        assert_eq!(script[first_mood].name, "edited");
        assert_eq!(script[second_mood].name, "mood");
        assert_eq!(script[speaker_mood].name, "mood");
    }

    #[test]
    fn local_tags_override_defaults_case_insensitively_and_preserve_order() {
        let source = "\
@speaker hero : en=\"Hero\"
  .voice(id=\"hero\")
  .mood(name=\"calm\")
  .speed(1.0)
hero: excited line .MOOD(name=\"happy\") .fx(kind=\"spark\")
";
        let script = parse(source).unwrap();
        let step = &script.steps[0];
        let names: Vec<&str> = step
            .tags
            .iter()
            .map(|&id| script[id].name.as_str())
            .collect();
        assert_eq!(names, vec!["voice", "speed", "MOOD", "fx"]);
        // Inherited tags are independent copies that preserve the speaker default source ranges.
        let default_tags = &script.speakers[0].default_tags;
        assert_ne!(step.tags[0], default_tags[0]);
        assert_ne!(step.tags[1], default_tags[2]);
        assert_eq!(
            script[step.tags[0]].source_range,
            script[default_tags[0]].source_range
        );
        assert_eq!(
            script[step.tags[1]].source_range,
            script[default_tags[2]].source_range
        );
    }

    #[test]
    fn project_imported_shared_speakers_inherit_default_tags_independently() {
        let mut project = ProjectContext::default();
        project.set_shared_speakers(vec![crate::SharedSpeaker {
            path: "shared/speakers.ktory".into(),
            line: 1,
            source: "@speaker hero : en=\"Hero\"\n  .voice(id=\"hero\")\n  .mood(name=\"calm\")\n"
                .into(),
        }]);
        let mut script = project
            .parse("hero: first\nHero: second .MOOD(name=\"alert\")\n")
            .unwrap();
        assert_eq!(script.speakers.len(), 1);
        let default_tags = script.speakers[0].default_tags.clone();
        let first_names: Vec<&str> = script.steps[0]
            .tags
            .iter()
            .map(|&id| script[id].name.as_str())
            .collect();
        assert_eq!(first_names, vec!["voice", "mood"]);
        let second_names: Vec<&str> = script.steps[1]
            .tags
            .iter()
            .map(|&id| script[id].name.as_str())
            .collect();
        assert_eq!(second_names, vec!["voice", "MOOD"]);

        let first_voice = script.steps[0].tags[0];
        let second_voice = script.steps[1].tags[0];
        assert_ne!(first_voice, second_voice);
        assert_ne!(first_voice, default_tags[0]);
        assert_eq!(
            script[first_voice].source_range,
            script[default_tags[0]].source_range
        );
        assert_eq!(
            script[second_voice].source_range,
            script[default_tags[0]].source_range
        );

        script[first_voice].name = "edited".into();
        assert_eq!(script[second_voice].name, "voice");
        assert_eq!(script[default_tags[0]].name, "voice");
    }
}
