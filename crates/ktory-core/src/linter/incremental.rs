use std::collections::HashMap;

use crate::ast::{BlockId, SectionLanguages, StepKind, Tag};
use crate::parser::{parse_lint_dialogue, parse_lint_document, LintRecovery};
use crate::{Diagnostic, TagDeclarations};

use super::{
    append_legacy_diagnostics, legacy_text, lint_document, syntax_diagnostic, translation_gaps,
};

/// Cached diagnostics for one document. A full check seeds the cache and
/// records the actual physical ranges of its parsed dialogue groups.
#[derive(Default)]
pub struct IncrementalLint {
    source: SourceLines,
    declarations: Option<TagDeclarations>,
    diagnostics: Vec<Diagnostic>,
    dialogue_at_line: Vec<Option<usize>>,
    dialogues: Vec<Dialogue>,
    languages: Vec<SectionLanguages>,
}

#[derive(Debug)]
pub struct LintUpdate<'a> {
    pub diagnostics: &'a [Diagnostic],
    pub incremental: bool,
}

#[derive(Clone, Copy)]
struct Dialogue {
    first: usize,
    last: usize,
    section: BlockId,
}

impl IncrementalLint {
    /// Replace the document or its project declarations and run a full check.
    pub fn reset(
        &mut self,
        source: String,
        declarations: Option<TagDeclarations>,
    ) -> LintUpdate<'_> {
        self.declarations = declarations;
        self.check(source);
        self.result(false)
    }

    /// Replace a zero-based physical line, excluding its newline. An invalid
    /// address leaves the cache untouched. Structural edits are checked in full.
    pub fn edit_line(&mut self, line: usize, text: String) -> Option<LintUpdate<'_>> {
        if line >= self.source.starts.len() || text.contains(['\r', '\n']) {
            return None;
        }
        let dialogue = self.dialogue_at_line.get(line).copied().flatten();
        let has_markup =
            |s: &str| s.contains("<.") || s.contains("</.") || legacy_text::might_have_markup(s);
        let incremental = !has_markup(self.source.line(line))
            && !has_markup(&text)
            && dialogue.is_some_and(|index| self.recheck(self.dialogues[index], line, &text));
        self.source.replace(line, text);
        if !incremental {
            self.check(self.source.join());
        }
        Some(self.result(incremental))
    }

    fn result(&self, incremental: bool) -> LintUpdate<'_> {
        LintUpdate {
            diagnostics: &self.diagnostics,
            incremental,
        }
    }

    fn check(&mut self, source: String) {
        self.source = SourceLines::new(source);
        self.dialogue_at_line.clear();
        self.dialogues.clear();
        self.languages.clear();
        let mut ranges = Vec::new();
        let mut recovery = LintRecovery::default();
        self.diagnostics =
            match parse_lint_document(&self.source.original, Some(&mut ranges), &mut recovery) {
                Ok((script, sections)) if recovery.legacy_guard_diagnostics.is_empty() => {
                    self.dialogue_at_line.resize(self.source.starts.len(), None);
                    for range in ranges {
                        let StepKind::Text {
                            section: Some(section),
                            ..
                        } = script[range.step].kind
                        else {
                            continue;
                        };
                        let first = range.first as usize - 1;
                        let last = range.last as usize - 1;
                        let dialogue = Dialogue {
                            first,
                            last,
                            section,
                        };
                        self.dialogue_at_line[first..=last].fill(Some(self.dialogues.len()));
                        self.dialogues.push(dialogue);
                    }
                    self.languages = script
                        .blocks
                        .iter()
                        .map(|block| block.languages.clone())
                        .collect();
                    lint_document(&script, &sections, self.declarations.as_ref())
                }
                Ok(_) => Vec::new(),
                Err(error) => vec![syntax_diagnostic(error)],
            };
        append_legacy_diagnostics(&mut self.diagnostics, recovery);
    }

    fn recheck(&mut self, dialogue: Dialogue, line: usize, replacement: &str) -> bool {
        let first_line = line == dialogue.first;
        let Some(prefix) = editable_prefix(self.source.line(line), first_line) else {
            return false;
        };
        if editable_prefix(replacement, first_line) != Some(prefix) {
            return false;
        }
        let mut before = String::new();
        let mut after = String::new();
        for current in dialogue.first..=dialogue.last {
            let old = self.source.line(current);
            if old.contains("'''") || old.contains('\u{f000}') {
                return false;
            }
            before.push_str(old);
            before.push('\n');
            after.push_str(if current == line { replacement } else { old });
            after.push('\n');
        }
        let Some((before, old_tags, old_localized)) = parse_lint_dialogue(&before) else {
            return false;
        };
        let Some((after, new_tags, new_localized)) = parse_lint_dialogue(&after) else {
            return false;
        };
        let (
            StepKind::Text {
                speaker: old_speaker,
                text_variants: old_variants,
                ..
            },
            StepKind::Text {
                speaker: new_speaker,
                text_variants: new_variants,
                ..
            },
        ) = (before.kind, after.kind)
        else {
            return false;
        };
        let languages = &self.languages[dialogue.section.0 as usize];
        if old_speaker != new_speaker
            || old_localized != new_localized
            || !translation_gaps(&old_variants, languages)
                .eq(translation_gaps(&new_variants, languages))
            || !same_tag_arguments(&old_tags, &new_tags)
        {
            return false;
        }

        // The same declarations, graph, speaker usage, tags, and translation
        // gaps leave the diagnostic order and messages unchanged. Inline tags
        // on the edited dialogue can move to different UTF-16 columns.
        let base = dialogue.first as u32;
        for diagnostic in &mut self.diagnostics {
            if !matches!(
                diagnostic.code.as_str(),
                "KTR_W007" | "KTR_W008" | "KTR_W009" | "KTR_W010" | "KTR_W011" | "KTR_W012"
            ) {
                continue;
            }
            let prior = (
                diagnostic.line,
                diagnostic.column,
                diagnostic.end_line,
                diagnostic.end_column,
            );
            if let Some((_, tag)) = old_tags
                .iter()
                .zip(&new_tags)
                .find(|(tag, _)| tag_range(tag, base) == prior)
            {
                (
                    diagnostic.line,
                    diagnostic.column,
                    diagnostic.end_line,
                    diagnostic.end_column,
                ) = tag_range(tag, base);
            }
        }
        true
    }
}

fn editable_prefix(line: &str, anchor: bool) -> Option<&str> {
    if line.contains("'''") || line.contains('\u{f000}') {
        return None;
    }
    let text = line.trim_start();
    if anchor {
        if text.is_empty() || text.starts_with(['@', '?', '#', '.', '*', '+', '[', '=', '-']) {
            return None;
        }
    } else if !text.starts_with('@') {
        return None;
    }
    if let Some((colon, character)) = line.char_indices().find(|&(_, c)| matches!(c, ':' | '：')) {
        Some(&line[..colon + character.len_utf8()])
    } else {
        // Bare narration uses the indentation as its prefix. Re-parsing the
        // anchor also rejects changed headers and empty/comment-only anchors.
        anchor.then_some(&line[..line.len() - text.len()])
    }
}

fn same_tag_arguments(old: &[Tag], new: &[Tag]) -> bool {
    old.len() == new.len()
        && old.iter().zip(new).all(|(a, b)| {
            a.name == b.name
                && a.positional_args == b.positional_args
                && a.named_args == b.named_args
                && a.duplicate_named_args == b.duplicate_named_args
        })
}

fn tag_range(tag: &Tag, base: u32) -> (u32, u32, u32, u32) {
    let (line, col, end_line, end_col) = tag.source_range;
    (line + base, col, end_line + base, end_col)
}

#[derive(Default)]
struct SourceLines {
    original: String,
    starts: Vec<usize>,
    edits: HashMap<usize, String>,
}

impl SourceLines {
    fn new(original: String) -> Self {
        let mut starts = vec![0];
        let mut bytes = original.bytes().enumerate().peekable();
        while let Some((i, value)) = bytes.next() {
            match value {
                b'\r' if bytes.peek().is_some_and(|&(_, next)| next == b'\n') => {}
                b'\r' | b'\n' => starts.push(i + 1),
                _ => {}
            }
        }
        Self {
            original,
            starts,
            edits: HashMap::new(),
        }
    }

    fn original_line(&self, line: usize) -> (&str, &str) {
        let end = self
            .starts
            .get(line + 1)
            .copied()
            .unwrap_or(self.original.len());
        let text = &self.original[self.starts[line]..end];
        let body = text.trim_end_matches(['\r', '\n']);
        (body, &text[body.len()..])
    }

    fn line(&self, line: usize) -> &str {
        self.edits
            .get(&line)
            .map_or_else(|| self.original_line(line).0, String::as_str)
    }

    fn replace(&mut self, line: usize, text: String) {
        if self.original_line(line).0 == text {
            self.edits.remove(&line);
        } else {
            self.edits.insert(line, text);
        }
    }

    fn join(&self) -> String {
        let mut source = String::with_capacity(self.original.len());
        for line in 0..self.starts.len() {
            let (original, ending) = self.original_line(line);
            source.push_str(self.edits.get(&line).map_or(original, String::as_str));
            source.push_str(ending);
        }
        source
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn replace_and_compare(
        cache: &mut IncrementalLint,
        source: &mut SourceLines,
        row: usize,
        text: &str,
        incremental: bool,
        declarations: Option<&TagDeclarations>,
    ) {
        source.replace(row, text.to_owned());
        let update = cache.edit_line(row, text.to_owned()).unwrap();
        assert_eq!(update.incremental, incremental, "{text}");
        assert_eq!(
            update.diagnostics,
            crate::lint(&source.join(), declarations)
        );
    }

    #[test]
    fn localized_edits_preserve_order_and_update_utf16_tag_ranges() {
        let source = concat!(
            "@defaultLang: zh\r\n@secondaryLang: en\r\n",
            "@speaker alice: en=Alice\r\n  .defaultTag\r\n",
            "-> Scene\r\n=== Scene ===\r\n  alice: 原文 .unknown .unknown\r\n",
            "    @en: First\r\n  -> end\r\n  : another .unknown\r\n",
        );
        let declarations = TagDeclarations::default();
        let mut cache = IncrementalLint::default();
        let start = cache.reset(source.into(), Some(declarations.clone()));
        assert_eq!(start.diagnostics, crate::lint(source, Some(&declarations)));
        let mut current = SourceLines::new(source.into());
        replace_and_compare(
            &mut cache,
            &mut current,
            6,
            "  alice: 新😀正文 .unknown .unknown // 注释",
            true,
            Some(&declarations),
        );
        replace_and_compare(
            &mut cache,
            &mut current,
            7,
            "    @en: Second version",
            true,
            Some(&declarations),
        );
        replace_and_compare(
            &mut cache,
            &mut current,
            7,
            "    @en:",
            false,
            Some(&declarations),
        );
        assert!(crate::lint(&current.join(), Some(&declarations))
            .iter()
            .any(|item| item.code == "KTR_W014"));
        replace_and_compare(
            &mut cache,
            &mut current,
            7,
            "    @en: Third version",
            false,
            Some(&declarations),
        );
        assert_eq!(
            cache.reset(current.join(), None).diagnostics,
            crate::lint(&current.join(), None)
        );
        replace_and_compare(
            &mut cache,
            &mut current,
            6,
            "  alice: 字 .unknown .unknown",
            true,
            None,
        );
    }

    #[test]
    fn falls_back_for_new_errors_flow_changes_and_raw_fences() {
        let source = "-> Scene\n=== Scene ===\n  : First\n  : Second\n";
        let mut cache = IncrementalLint::default();
        cache.reset(source.into(), None);
        let mut current = SourceLines::new(source.into());
        replace_and_compare(&mut cache, &mut current, 2, "  : > literal", true, None);
        replace_and_compare(
            &mut cache,
            &mut current,
            2,
            "  : First <.wait(1)>",
            false,
            None,
        );
        replace_and_compare(
            &mut cache,
            &mut current,
            2,
            "  : <.b>First</.b>",
            false,
            None,
        );
        replace_and_compare(&mut cache, &mut current, 2, "  : First </.b>", false, None);
        replace_and_compare(&mut cache, &mut current, 2, "  : Repaired", false, None);
        replace_and_compare(&mut cache, &mut current, 3, "  : '''", false, None);
        replace_and_compare(&mut cache, &mut current, 3, "  -> Missing", false, None);
        replace_and_compare(
            &mut cache,
            &mut current,
            3,
            "  : Repaired again",
            false,
            None,
        );
        replace_and_compare(&mut cache, &mut current, 3, "  : Synchronous", true, None);
        assert!(cache.edit_line(99, "unchanged".into()).is_none());
        assert!(cache.edit_line(3, "\n  : text".into()).is_none());
    }

    #[test]
    fn conditional_header_edits_recheck_the_whole_block() {
        let source = "#if ready\n  : first\n#elif next\n  : second\n#else\n  : fallback";
        let mut cache = IncrementalLint::default();
        let mut current = SourceLines::new(source.into());
        assert!(cache.reset(source.into(), None).diagnostics.is_empty());
        replace_and_compare(&mut cache, &mut current, 0, "#if active", false, None);
        replace_and_compare(&mut cache, &mut current, 2, "#elif open", false, None);
        replace_and_compare(&mut cache, &mut current, 4, "#else:", false, None);
        assert!(crate::lint(&current.join(), None)[0]
            .message
            .contains("do not use a colon"));
        replace_and_compare(&mut cache, &mut current, 4, "#else", false, None);
        replace_and_compare(&mut cache, &mut current, 3, "  : changed", true, None);
    }

    #[test]
    fn bare_narration_edits_keep_their_anchor_and_indentation() {
        let source = "-> Scene\n=== Scene ===\n  旁白一\n    @en: First\n  旁白二\n";
        let mut cache = IncrementalLint::default();
        cache.reset(source.into(), None);
        let mut current = SourceLines::new(source.into());
        replace_and_compare(&mut cache, &mut current, 2, "  修改后的旁白。", true, None);
        replace_and_compare(
            &mut cache,
            &mut current,
            2,
            "  defaultLang = fr",
            false,
            None,
        );
        replace_and_compare(&mut cache, &mut current, 2, "  恢复后的旁白。", false, None);
        replace_and_compare(
            &mut cache,
            &mut current,
            2,
            "  // 删除对白锚点",
            false,
            None,
        );
        replace_and_compare(&mut cache, &mut current, 2, "  再次恢复。", false, None);
        replace_and_compare(
            &mut cache,
            &mut current,
            2,
            "  恢复后再次编辑。",
            true,
            None,
        );
    }
}
