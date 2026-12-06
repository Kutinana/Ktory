use crate::ast::*;
use crate::dotnet::{eq_regex_ci, section_name_character};
use crate::text::{self, RawSpanEnds, RawText};

#[derive(Debug)]
struct SourceLine {
    number: u32,
    indent: u32,
    text: String,
    prefix: u32,
    raw_span_ends: RawSpanEnds,
}
impl SourceLine {
    fn locate(&self, offset: u32) -> (u32, u32) {
        for &(end, line, col) in self.raw_span_ends.iter().rev() {
            if offset >= end {
                return (line, col + offset - end);
            }
        }
        (self.number, offset + 1)
    }
    fn locate_tags(&self, tags: &mut [Tag], suffix: &str) {
        let offset = self.prefix + utf16_len(&self.text) - utf16_len(suffix);
        for tag in tags {
            let (l, c) = self.locate(offset + tag.source_range.1 - 1);
            let (el, ec) = self.locate(offset + tag.source_range.3 - 2);
            tag.source_range = (l, c, el, ec + 1);
        }
    }
    fn tags(&self, suffix: &str, file: &mut Script) -> Vec<TagId> {
        let mut tags = text::parse_tags(suffix);
        self.locate_tags(&mut tags, suffix);
        tags.into_iter().map(|t| file.add_tag(t)).collect()
    }
    fn trailing(&self, content: &mut String, file: &mut Script, target: &mut Vec<TagId>) {
        if let Some((clean, mut tags)) = text::trailing_tags(content) {
            self.locate_tags(&mut tags, content);
            *content = clean;
            target.extend(tags.into_iter().map(|t| file.add_tag(t)));
        }
    }
}
fn locale_code(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}
fn section_name(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| matches!(c, '_' | '-') || section_name_character(c))
}

fn section(s: &str) -> Option<&str> {
    let label = s.strip_prefix("===")?.strip_suffix("===")?.trim();
    section_name(label).then_some(label)
}
// ^@?(defaultLang|primaryLang|secondaryLang)\s*[:=]\s*(.*)$
fn language(s: &str) -> Option<(&str, &str)> {
    let s = s.strip_prefix('@').unwrap_or(s);
    let index = s.find([':', '='])?;
    let name = s[..index].trim_end();
    ["defaultLang", "primaryLang", "secondaryLang"]
        .iter()
        .any(|n| eq_regex_ci(n, name))
        .then_some((name, s[index + 1..].trim_start()))
}
// ^@tagCheck\s*:\s*(.*)$
fn tag_check(s: &str) -> Option<&str> {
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
fn guard(s: &str) -> Option<(&str, &str, usize)> {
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
fn parse_language(line: &SourceLine, settings: &mut SectionLanguages) -> Result<bool, SyntaxError> {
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
    if eq_ci(name, "defaultLang") {
        settings.default_language = Some(value.into());
    } else if eq_ci(name, "primaryLang") {
        settings.primary_language = Some(value.into());
    } else {
        settings.secondary_language = Some(value.into());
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
    let mut result = vec![];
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
fn preprocess(source: &str, raw_text: &mut RawText) -> Result<Vec<SourceLine>, SyntaxError> {
    let physical_lines = split_lines(source);
    let mut result = vec![];
    let mut physical = 0;
    let mut in_header = true;
    while physical < physical_lines.len() {
        let line = physical_lines[physical];
        let line_number = physical as u32 + 1;
        let head = line.trim_start();
        let tag_meta = in_header && tag_check(head).is_some();
        let head = guard(head).map_or(head, |(_, t, _)| t.trim_start());
        let text_line = !["#", ".", "->", "=>", "===", "@speaker"]
            .iter()
            .any(|p| head.starts_with(p))
            && language(head).is_none()
            && !tag_meta;
        let (uncommented, raw_span_ends) = if text_line {
            raw_text.protect_line(line, &physical_lines, &mut physical)?
        } else {
            (text::strip_comment(line), vec![])
        };
        physical += 1;
        let trimmed = uncommented.trim_start();
        if trimmed.is_empty() {
            continue;
        }
        let indent = line
            .chars()
            .take_while(|c| matches!(c, ' ' | '\t'))
            .map(|c| if c == '\t' { 2 } else { 1 })
            .sum();
        in_header = in_header && (tag_meta || language(trimmed).is_some());
        result.push(SourceLine {
            number: line_number,
            indent,
            text: trimmed.trim_end().into(),
            prefix: utf16_len(&uncommented) - utf16_len(trimmed),
            raw_span_ends,
        });
    }
    Ok(result)
}
pub fn parse(source: &str) -> Result<Script, SyntaxError> {
    let mut raw_text = RawText::new(source);
    let lines = preprocess(source, &mut raw_text)?;
    let mut p = Parser {
        file: Script::default(),
        lines: &lines,
        index: 0,
        raw_text,
    };
    p.run()?;
    let mut f = p.file;
    let normalized;
    let fingerprint_source = if source.contains('\r') {
        normalized = source.replace("\r\n", "\n").replace('\r', "\n");
        normalized.as_str()
    } else {
        source
    };
    f.source_fingerprint = Some(crate::sha256::hex_digest(fingerprint_source.as_bytes()));
    f.bind();
    crate::validator::validate(&mut f)?;
    f.bind_auto();
    Ok(f)
}
struct Parser<'a> {
    file: Script,
    lines: &'a [SourceLine],
    index: usize,
    raw_text: RawText,
}
impl Parser<'_> {
    fn run(&mut self) -> Result<(), SyntaxError> {
        while let Some(line) = self.lines.get(self.index) {
            if !parse_language(line, &mut self.file.blocks[0].declared_languages)? {
                let Some(value) = tag_check(&line.text) else {
                    break;
                };
                if !eq_ci(value, "off") {
                    return Err(SyntaxError::new(
                        "@tagCheck only supports 'off'.",
                        line.number,
                        line.indent + 1,
                    ));
                }
                self.file.tag_check_disabled = true;
            }
            self.index += 1;
        }
        let mut block = BlockId(0);
        let mut section_indent = 0;
        while let Some(line) = self.lines.get(self.index) {
            if block.0 != 0 && line.indent <= section_indent {
                block = BlockId(0);
            }
            if line.text.starts_with("@speaker") {
                self.parse_speaker()?;
                continue;
            }
            if let Some(label) = section(&line.text) {
                let num = line.number;
                if eq_ci(label, "root") {
                    return Err(SyntaxError::new(
                        format!(
                            "Section label 'root' is reserved for the root block (at line {num})."
                        ),
                        num,
                        1,
                    ));
                }
                if let Some(old) = self.file.find_block(label) {
                    return Err(SyntaxError::new(format!("Duplicate section '=== {label} ===' at line {num}. A section with this name is already defined at line {}.",self.file[old].start_line_number),num,1));
                }
                block = self.file.add_block(Block::new(label.into(), num, false));
                section_indent = line.indent;
                self.index += 1;
                while let Some(next) = self.lines.get(self.index) {
                    if next.indent <= section_indent
                        || !parse_language(next, &mut self.file[block].declared_languages)?
                    {
                        break;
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
        let declared = self.file.blocks[0]
            .declared_languages
            .default_language
            .clone();
        self.file.has_explicit_default_lang = declared.is_some();
        self.file.default_lang =
            declared.or_else(|| self.file.has_localization.then(|| "zh".into()));
        Ok(())
    }
    fn parse_speaker(&mut self) -> Result<(), SyntaxError> {
        let line = &self.lines[self.index];
        let Some((id, mappings)) = speaker_decl(&line.text) else {
            return Err(SyntaxError::new(format!("Invalid @speaker declaration '{}'. Expected format: '@speaker: zh=\"...\" | en=\"...\"' or '@speaker id: zh=\"...\" | en=\"...\"'",line.text),line.number,line.indent));
        };
        let mut speaker = Speaker {
            id: id.map(str::to_owned),
            line_number: line.number,
            default_tags: vec![],
            aliases: id.map_or_else(Vec::new, |id| vec![id.into()]),
            display_names: vec![],
        };
        for seg in mappings.split('|').map(str::trim).filter(|s| !s.is_empty()) {
            let Some(i) = seg.find('=').or_else(|| seg.find(':')) else {
                return Err(SyntaxError::new(format!("Invalid speaker mapping segment '{seg}' in line '{}'. Expected format: lang=\"name\" or lang=name",line.text),line.number,line.indent));
            };
            let lang = seg[..i].trim();
            let val = unquote(seg[i + 1..].trim());
            if lang.is_empty() || val.is_empty() {
                return Err(SyntaxError::new(
                    format!(
                        "Speaker mapping '{seg}' contains empty language or name in line '{}'.",
                        line.text
                    ),
                    line.number,
                    line.indent,
                ));
            }
            set_ci(&mut speaker.display_names, lang.into(), val.into());
            if !speaker.aliases.iter().any(|s| s == val) {
                speaker.aliases.push(val.into());
            }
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
            reject_language(child, &child.text)?;
            let Some(mut tags) = text::strict_tags(&child.text) else {
                return Err(SyntaxError::new(
                    "A speaker default block accepts only decorator lines.",
                    child.number,
                    child.indent + 1,
                ));
            };
            child.locate_tags(&mut tags, &child.text);
            speaker
                .default_tags
                .extend(tags.into_iter().map(|t| self.file.add_tag(t)));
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
        for alias in &speaker.aliases {
            if let Some((_, existing)) =
                self.file.speakers_by_alias.iter().find(|(a, _)| a == alias)
            {
                return Err(SyntaxError::new(format!("Speaker alias '{alias}' is already defined at line {}, duplicate or re-declaration at line {} is forbidden.",self.file[*existing].line_number,line.number),line.number,1));
            }
        }
        let aliases = speaker.aliases.clone();
        let id = self.file.add_speaker(speaker);
        self.file
            .speakers_by_alias
            .extend(aliases.into_iter().map(|a| (a, id)));
        Ok(())
    }
    fn parse_step(&mut self, previous: Option<StepId>) -> Result<Option<StepId>, SyntaxError> {
        let line = &self.lines[self.index];
        let structural = guard(&line.text).map_or(line.text.as_str(), |(_, t, _)| t.trim());
        reject_language(line, structural)?;
        if legacy_header(structural) {
            return Err(SyntaxError::new("Legacy #parallel/#lane syntax is no longer supported. Migrate to #.track(source=..., name=...) and explicit #.awaitTrack(name=...) where completion is required.",line.number,line.indent+1));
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
            let tags = line.tags(&line.text, &mut self.file);
            self.file[prev].tags.extend(tags);
            self.index += 1;
            return Ok(None);
        }
        if line.text.starts_with("->") || line.text.starts_with("=>") {
            let mut step = flow(&line.text, line.number);
            self.index += 1;
            self.following_tags(&mut step, line.indent);
            return Ok(Some(self.file.add_step(step)));
        }
        if structural.starts_with('#') {
            return self.parse_directive().map(Some);
        }
        self.parse_text().map(Some)
    }
    fn following_tags(&mut self, step: &mut Step, indent: u32) {
        while let Some(line) = self.lines.get(self.index) {
            if line.indent < indent || !line.text.starts_with('.') {
                break;
            }
            step.tags.extend(line.tags(&line.text, &mut self.file));
            self.index += 1;
        }
    }
    fn parse_directive(&mut self) -> Result<StepId, SyntaxError> {
        let line = &self.lines[self.index];
        let guard = guard(&line.text);
        let rest = guard.map_or(line.text.as_str(), |(_, s, _)| s.trim())[1..].trim_start();
        let (name, suffix) = if let Some(i) = rest.find('.').or_else(|| rest.find(' ')) {
            (rest[..i].trim(), &rest[i..])
        } else {
            (rest.trim(), "")
        };
        let tags = line.tags(suffix, &mut self.file);
        self.index += 1;
        let mut has_items = false;
        for child in &self.lines[self.index..] {
            if child.indent <= line.indent {
                break;
            }
            if child.text.starts_with('.') {
                continue;
            }
            has_items = item_content(&child.text).is_some();
            break;
        }
        let kind = if has_items {
            StepKind::Container {
                name: if name.is_empty() {
                    "choice".into()
                } else {
                    name.into()
                },
                items: vec![],
            }
        } else {
            StepKind::Directive { name: name.into() }
        };
        let mut step = Step::new(kind, line.number);
        step.tags = tags;
        set_guard(&mut step, line, guard);
        if has_items {
            while let Some(child) = self.lines.get(self.index) {
                if child.indent <= line.indent {
                    break;
                }
                if child.text.starts_with('.') {
                    step.tags.extend(child.tags(&child.text, &mut self.file));
                    self.index += 1;
                    continue;
                }
                if item_content(&child.text).is_some() {
                    let item = self.parse_item()?;
                    if let StepKind::Container { items, .. } = &mut step.kind {
                        items.push(item);
                    }
                    continue;
                }
                break;
            }
        } else {
            self.following_tags(&mut step, line.indent);
        }
        Ok(self.file.add_step(step))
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
        let (content, segments) = self.raw_text.desugar(unquote(label), line.number)?;
        set_ci(&mut item.label_variants, locale.into(), content);
        item.label_variant_segments
            .retain(|(k, _)| !eq_ci(k, locale));
        if let Some(segments) = segments {
            set_ci(&mut item.label_variant_segments, locale.into(), segments);
        }
        Ok(())
    }
    fn parse_item(&mut self) -> Result<ItemId, SyntaxError> {
        let line = &self.lines[self.index];
        let (marker, content, content_idx) = item_content(&line.text).expect("item");
        let mut content = content.trim();
        self.index += 1;
        let mut item = ContainerItem {
            id: format!("option-{}", line.number),
            marker,
            line_number: line.number,
            section: None,
            guard_column: 1,
            guard_condition: None,
            guard_expression_source: None,
            tags: vec![],
            label_variants: vec![],
            label_variant_segments: vec![],
            inline_steps: vec![],
            target_jump: None,
        };
        if let Some((g, rest, idx)) = guard(content) {
            item.guard_expression_source = Some(g.into());
            item.guard_condition = Some(g.trim().into());
            item.guard_column =
                line.prefix + utf16_len(&line.text[..content_idx]) + utf16_len(&content[..idx]) + 1;
            content = rest.trim();
        }
        while let (Some(start), Some(end)) = (content.find('['), content.find(']')) {
            if end <= start || content.starts_with("->") || content.starts_with("=>") {
                break;
            }
            self.label_variant(&mut item, line, content[start + 1..end].trim())?;
            content = content[end + 1..].trim();
        }
        if content.starts_with("->") || content.starts_with("=>") {
            item.target_jump = Some(self.file.add_step(flow(content, line.number)));
        } else if content.starts_with('.') {
            item.tags.extend(line.tags(content, &mut self.file));
        }
        let mut in_head = item.target_jump.is_none();
        let mut anchor = if item.target_jump.is_some() {
            line.text.as_str()
        } else {
            ""
        };
        while let Some(child) = self.lines.get(self.index) {
            if child.indent <= line.indent {
                break;
            }
            reject_language(child, &child.text)?;
            if item.target_jump.is_some() {
                return Err(SyntaxError::new(format!("Option line jump shorthand '{}' cannot be combined with an indented branch body at line {}. Either use the inline shorthand without a body, or write the control flow statement inside the indented body.",line.text.trim(),child.number),child.number,child.indent));
            }
            if in_head {
                if child.text.starts_with('[') && child.text.ends_with(']') {
                    self.label_variant(
                        &mut item,
                        child,
                        child.text[1..child.text.len() - 1].trim(),
                    )?;
                    self.index += 1;
                    continue;
                }
                if child.text.starts_with('.') {
                    item.tags.extend(child.tags(&child.text, &mut self.file));
                    self.index += 1;
                    continue;
                }
                in_head = false;
                anchor = &child.text;
            }
            if child.text.starts_with('[') && child.text.ends_with(']') && child.text.contains('@')
            {
                return Err(SyntaxError::new(format!("Option text variant '{}' cannot appear after branch execution anchor '{anchor}' at line {}. All option text variants and decorators must appear before the first branch statement.",child.text,child.number),child.number,child.indent));
            }
            if let Some(step) = self.parse_step(item.inline_steps.last().copied())? {
                item.inline_steps.push(step);
            }
        }
        Ok(self.file.add_item(item))
    }
    fn parse_text(&mut self) -> Result<StepId, SyntaxError> {
        let line = &self.lines[self.index];
        let g = guard(&line.text);
        let text = g.map_or(line.text.as_str(), |(_, s, _)| s.trim());
        let (speaker, content) = if let Some(i) = text.find([':', '：']) {
            let speaker = text[..i].trim();
            (
                (!speaker.is_empty()).then(|| speaker.to_owned()),
                text[i + text[i..].chars().next().unwrap().len_utf8()..].trim(),
            )
        } else {
            (None, text)
        };
        let mut variants = vec![];
        let mut variant_segments: Vec<(String, Vec<TextSegment>)> = vec![];
        let mut tags = vec![];
        if !content.is_empty() {
            let mut content = content.to_owned();
            line.trailing(&mut content, &mut self.file, &mut tags);
            let (value, segments) = self.raw_text.desugar(&content, line.number)?;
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
            reject_language(next, &next.text)?;
            if next.text.starts_with('.') {
                tags.extend(next.tags(&next.text, &mut self.file));
                self.index += 1;
                continue;
            }
            if let Some((locale, content)) = variant(&next.text) {
                self.file.has_localization = true;
                let mut content = content.trim().to_owned();
                next.trailing(&mut content, &mut self.file, &mut tags);
                let (value, segments) = self.raw_text.desugar(&content, next.number)?;
                set_ci(&mut variants, locale.into(), value);
                variant_segments.retain(|(key, _)| !eq_ci(key, locale));
                if let Some(s) = segments {
                    set_ci(&mut variant_segments, locale.into(), s);
                }
                self.index += 1;
                continue;
            }
            break;
        }
        let mut step = Step::new(
            StepKind::Text {
                speaker,
                text_variants: variants,
                text_variant_segments: variant_segments,
                section: None,
            },
            line.number,
        );
        step.tags = tags;
        set_guard(&mut step, line, g);
        Ok(self.file.add_step(step))
    }
}
fn set_guard(step: &mut Step, line: &SourceLine, g: Option<(&str, &str, usize)>) {
    step.guard_column = line.prefix + 1;
    if let Some((expression, _, idx)) = g {
        step.guard_expression_source = Some(expression.into());
        step.guard_condition = Some(expression.trim().into());
        step.guard_column += utf16_len(&line.text[..idx]);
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
    fn source_fingerprint_normalizes_line_endings() {
        let script = parse(":甲😀\r\n:乙\r:丙\n").unwrap();
        assert_eq!(
            script.source_fingerprint.as_deref(),
            Some("93d78518d03cb648272f07c0046d0c16e97ff7d6ae5fbde161e8212ccdc6ea66"),
        );
    }

    #[test]
    fn utf16_columns_with_cjk_emoji_and_combining_marks() {
        let parsed = parse("\t:汉😀e\u{301} .foo").unwrap();
        assert_eq!(parsed.tags[0].source_range, (1, 9, 1, 13));
        let parsed = parse("\u{3000}? {汉😀e\u{301}} :content").unwrap();
        assert_eq!(parsed.steps[0].guard_column, 5);
        assert_eq!(
            parsed.steps[0].guard_condition.as_deref(),
            Some("汉😀e\u{301}")
        );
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
        assert!(text_variant_segments[0].1[0].is_literal);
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
}
