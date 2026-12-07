use std::borrow::Cow;

use crate::ast::*;
use crate::dotnet::{digit, letter, parse_f64, parse_i64};
fn name_char(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphanumeric() || c == '_'
    } else {
        letter(c) || digit(c)
    }
}

fn scalar(s: &str) -> TagValue {
    if eq_ci(s, "true") {
        return TagValue::Bool(true);
    }
    if eq_ci(s, "false") {
        return TagValue::Bool(false);
    }
    if eq_ci(s, "null") {
        return TagValue::String("null".into());
    }
    if let Some(n) = parse_i64(s) {
        return TagValue::Integer(n);
    }
    if let Some(n) = parse_f64(s) {
        return TagValue::Number(n);
    }
    TagValue::String(s.into())
}

struct TagScanner<'a> {
    input: &'a str,
    byte: usize,
    column: u32,
}

impl<'a> TagScanner<'a> {
    fn peek(&self) -> Option<char> {
        self.input[self.byte..].chars().next()
    }

    fn advance(&mut self, c: char) {
        self.byte += c.len_utf8();
        self.column += c.len_utf16() as u32;
    }

    fn take_while(&mut self, keep: impl Fn(char) -> bool) -> &'a str {
        let start = self.byte;
        while let Some(c) = self.peek().filter(|&c| keep(c)) {
            self.advance(c);
        }
        &self.input[start..self.byte]
    }

    fn read_string(&mut self, quote: char, strict: bool) -> Option<TagValue> {
        self.advance(quote);
        let mut segment = self.byte;
        let mut value = String::new();
        while let Some(c) = self.peek() {
            let end = self.byte;
            self.advance(c);
            if c == quote {
                value.push_str(&self.input[segment..end]);
                return Some(TagValue::String(value));
            }
            if c == '\\' {
                if let Some(escaped) = self.peek() {
                    value.push_str(&self.input[segment..end]);
                    value.push(escaped);
                    self.advance(escaped);
                    segment = self.byte;
                }
            }
        }
        if strict {
            return None;
        }
        value.push_str(&self.input[segment..]);
        Some(TagValue::String(value))
    }

    fn arguments(&mut self, tag: &mut Tag, strict: bool) -> Option<()> {
        loop {
            self.take_while(|c| is_ws(c) || c == ',');
            let Some(start) = self.peek() else {
                return (!strict).then_some(());
            };
            if start == ')' {
                self.advance(start);
                return Some(());
            }
            let mut key = "";
            let value = if matches!(start, '"' | '\'') {
                self.read_string(start, strict)?
            } else {
                let token = self
                    .take_while(|c| !matches!(c, '=' | ':' | ',' | ')'))
                    .trim();
                if let Some(separator @ ('=' | ':')) = self.peek() {
                    key = token;
                    self.advance(separator);
                    self.take_while(is_ws);
                    if let Some(quote @ ('"' | '\'')) = self.peek() {
                        self.read_string(quote, strict)?
                    } else {
                        scalar(self.take_while(|c| !matches!(c, ',' | ')')).trim())
                    }
                } else {
                    scalar(token)
                }
            };
            if key.is_empty() {
                tag.positional_args.push(value);
            } else {
                if get_ci(&tag.named_args, key).is_some() {
                    tag.duplicate_named_args.push(key.into());
                }
                set_ci(&mut tag.named_args, key.into(), value);
            }
        }
    }
}

fn col(chars: &[char], i: usize) -> u32 {
    chars[..i].iter().map(|c| c.len_utf16() as u32).sum::<u32>() + 1
}
fn tags(input: &str, column: u32, strict: bool) -> Option<Vec<Tag>> {
    let mut scanner = TagScanner {
        input,
        byte: 0,
        column,
    };
    let mut result = vec![];
    while let Some(start) = scanner.peek() {
        if is_ws(start) {
            scanner.advance(start);
            continue;
        }
        let start_column = scanner.column;
        scanner.advance(start);
        if start != '.' {
            if strict {
                return None;
            }
            continue;
        }
        if strict
            && !scanner.peek().is_some_and(|c| {
                c.is_ascii_alphabetic() || c == '_' || (!c.is_ascii() && letter(c))
            })
        {
            return None;
        }
        let name = scanner.take_while(name_char);
        if name.is_empty() {
            continue;
        }
        let mut tag = Tag {
            name: name.into(),
            ..Default::default()
        };
        if scanner.peek() == Some('(') {
            scanner.advance('(');
            scanner.arguments(&mut tag, strict)?;
        }
        tag.source_range = (0, start_column, 0, scanner.column);
        result.push(tag);
    }
    if strict && result.is_empty() {
        None
    } else {
        Some(result)
    }
}
pub(crate) fn parse_tags(input: &str) -> Vec<Tag> {
    tags(input, 1, false).unwrap_or_default()
}
pub(crate) fn strict_tags(input: &str) -> Option<Vec<Tag>> {
    tags(input, 1, true)
}

fn uri_scheme(mut reversed_prefix: impl Iterator<Item = char>) -> bool {
    reversed_prefix.next() == Some(':')
        && reversed_prefix
            .take_while(|&c| letter(c) || digit(c) || matches!(c, '+' | '-' | '.'))
            .last()
            .is_some_and(letter)
}
pub(crate) fn strip_comment(s: &str) -> &str {
    if !s.contains("//") {
        return s;
    }
    let mut quote = false;
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '"' => quote = !quote,
            '/' if !quote && chars.peek().is_some_and(|&(_, next)| next == '/') => {
                if !uri_scheme(s[..i].chars().rev()) {
                    return &s[..i];
                }
                chars.next();
            }
            _ => {}
        }
    }
    s
}
pub(crate) fn trailing_tags(s: &str) -> Option<(&str, Vec<Tag>)> {
    if !s.contains('.') {
        return None;
    }
    let mut chars = s.char_indices();
    let mut after_space = true;
    let (mut quote, mut bracket, mut brace) = (false, 0u32, 0u32);
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                after_space = chars.next().is_some_and(|(_, escaped)| is_ws(escaped));
                continue;
            }
            '"' => quote = !quote,
            _ if quote => {}
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            '{' => brace += 1,
            '}' => brace = brace.saturating_sub(1),
            '.' if bracket == 0 && brace == 0 && after_space => {
                if let Some(found) = tags(&s[i..], utf16_len(&s[..i]) + 1, true) {
                    return Some((s[..i].trim_end(), found));
                }
            }
            _ => {}
        }
        after_space = is_ws(c);
    }
    None
}
pub(crate) struct RawText {
    prefix: String,
    literals: Vec<String>,
}
pub(crate) type RawSpanEnds = Vec<(u32, u32, u32)>;
impl RawText {
    pub(crate) fn new(source: &str) -> Self {
        let mut prefix = "\u{f000}raw".to_string();
        while source.contains(&prefix) {
            prefix.push('x');
        }
        Self {
            prefix,
            literals: vec![],
        }
    }
    pub(crate) fn protect_line<'a>(
        &mut self,
        mut line: &'a str,
        lines: &[&'a str],
        physical: &mut usize,
    ) -> Result<(Cow<'a, str>, RawSpanEnds), SyntaxError> {
        let mut c: Vec<char> = line.chars().collect();
        let mut i = 0;
        let mut out = String::new();
        let mut spans = vec![];
        let mut quoted = false;
        while i < c.len() {
            let ch = c[i];
            if ch == '\\' && i + 1 < c.len() {
                out.push(ch);
                out.push(c[i + 1]);
                i += 2;
                continue;
            }
            if ch == '"' {
                quoted = !quoted;
            }
            if !quoted && ch == '/' && c.get(i + 1) == Some(&'/') {
                if !uri_scheme(c[..i].iter().rev().copied()) {
                    break;
                }
                out.push_str("//");
                i += 2;
                continue;
            }
            if !quoted && ch == '.' && (i == 0 || is_ws(c[i - 1])) {
                let stripped = strip_comment(line);
                let offset = c[..i].iter().map(|c| c.len_utf8()).sum();
                if let Some(suffix) = stripped
                    .get(offset..)
                    .filter(|suffix| strict_tags(suffix).is_some())
                {
                    out.push_str(suffix);
                    break;
                }
            }
            let n = if ch == '\'' { quote_run(&c, i) } else { 0 };
            if n < 3 {
                out.push(ch);
                i += 1;
                continue;
            }
            let opening_line = *physical as u32 + 1;
            let opening_col = col(&c, i);
            i += n;
            let mut literal = String::new();
            loop {
                if i == c.len() {
                    *physical += 1;
                    let Some(next) = lines.get(*physical) else {
                        return Err(SyntaxError::new(
                            format!(
                                "Unterminated raw text fence; expected {n} ASCII single quotes."
                            ),
                            opening_line,
                            opening_col,
                        ));
                    };
                    line = next;
                    c = line.chars().collect();
                    literal.push('\n');
                    i = 0;
                    continue;
                }
                let run = quote_run(&c, i);
                if run == n {
                    i += run;
                    break;
                }
                let count = run.max(1);
                literal.extend(c[i..i + count].iter());
                i += count;
            }
            out.push_str(&format!("{}{}\u{f001}", self.prefix, self.literals.len()));
            spans.push((utf16_len(&out), *physical as u32 + 1, col(&c, i)));
            self.literals.push(normalize_block(&literal));
        }
        Ok((Cow::Owned(out), spans))
    }
    pub(crate) fn desugar(
        &self,
        text: &str,
        line: u32,
    ) -> Result<(String, Option<Vec<TextSegment>>), SyntaxError> {
        let text = desugar(text, line)?;
        if self.literals.is_empty() {
            return Ok((text, None));
        }
        let mut pieces = vec![];
        let mut content = String::new();
        let mut cursor = 0;
        while let Some(start) = text[cursor..].find(&self.prefix) {
            let start = cursor + start;
            let end = start + text[start..].find('\u{f001}').expect("protected span");
            let id: usize = text[start + self.prefix.len()..end]
                .parse()
                .expect("protected span id");
            if start > cursor {
                pieces.push(TextSegment {
                    content: text[cursor..start].into(),
                    is_literal: false,
                });
            }
            pieces.push(TextSegment {
                content: self.literals[id].clone(),
                is_literal: true,
            });
            cursor = end + '\u{f001}'.len_utf8();
        }
        if pieces.is_empty() {
            return Ok((text, None));
        }
        if cursor < text.len() {
            pieces.push(TextSegment {
                content: text[cursor..].into(),
                is_literal: false,
            });
        }
        for p in &pieces {
            content.push_str(&p.content);
        }
        Ok((content, Some(pieces)))
    }
}
fn quote_run(c: &[char], i: usize) -> usize {
    c[i..].iter().take_while(|&&x| x == '\'').count()
}
fn indent(s: &str) -> usize {
    s.chars()
        .take_while(|c| matches!(c, ' ' | '\t'))
        .map(|c| if c == '\t' { 2 } else { 1 })
        .sum()
}
fn layout_blank(s: &str) -> bool {
    s.trim_matches([' ', '\t']).is_empty()
}
fn normalize_block(s: &str) -> String {
    let Some((first, mut text)) = s.split_once('\n') else {
        return s.into();
    };
    if !layout_blank(first) {
        return s.into();
    }
    if let Some((body, last)) = text.rsplit_once('\n') {
        if layout_blank(last) {
            text = body;
        } else if layout_blank(text) {
            return String::new();
        }
    } else if layout_blank(text) {
        return String::new();
    }
    let lines: Vec<_> = text.split('\n').collect();
    let common = lines
        .iter()
        .filter(|l| !layout_blank(l))
        .map(|l| indent(l))
        .min()
        .unwrap_or(0);
    let mut output = vec![];
    for l in lines {
        let mut removed = 0;
        let mut bytes = 0;
        for c in l.chars() {
            if removed >= common || !matches!(c, ' ' | '\t') {
                break;
            }
            bytes += 1;
            removed += if c == '\t' { 2 } else { 1 };
        }
        output.push(format!(
            "{}{}",
            " ".repeat(removed.saturating_sub(common)),
            &l[bytes..]
        ));
    }
    output.join("\n")
}
fn replace_ruby(text: &str) -> String {
    // \[([^\[\]\r\n]+)\]\{([^{}\r\n]+)\}
    let mut result = String::new();
    let mut i = 0;
    while i < text.len() {
        let c = text[i..].chars().next().unwrap();
        if c == '[' {
            let base_start = i + 1;
            let base_len = text[base_start..]
                .find(['[', ']', '\r', '\n'])
                .unwrap_or(text.len() - base_start);
            let base_end = base_start + base_len;
            if base_len > 0 && text[base_end..].starts_with("]{") {
                let ruby_start = base_end + 2;
                let ruby_len = text[ruby_start..]
                    .find(['{', '}', '\r', '\n'])
                    .unwrap_or(text.len() - ruby_start);
                let ruby_end = ruby_start + ruby_len;
                if ruby_len > 0 && text[ruby_end..].starts_with('}') {
                    result.push_str(&format!(
                        "<ruby=\"{}\">{}</ruby>",
                        &text[ruby_start..ruby_end],
                        &text[base_start..base_end]
                    ));
                    i = ruby_end + 1;
                    continue;
                }
            }
        }
        result.push(c);
        i += c.len_utf8();
    }
    result
}
fn replace_markup(text: &str, delimiter: &str, tag: &str, single: bool) -> String {
    // \*\*(.+?)\*\*, __( .+? )__ (without spaces), ~~(.+?)~~
    // (?<!\*)\*(?!\*)(.+?)(?<!\*)\*(?!\*) and corresponding underscore regex
    let mut result = String::new();
    let mut i = 0;
    let valid = |pos: usize| {
        text[pos..].starts_with(delimiter)
            && (!single
                || (!text[..pos].ends_with(delimiter)
                    && !text[pos + delimiter.len()..].starts_with(delimiter)))
    };
    while i < text.len() {
        let c = text[i..].chars().next().unwrap();
        if valid(i) {
            let start = i + delimiter.len();
            let mut end = start;
            while end < text.len() && !text[end..].starts_with('\n') {
                if end > start && valid(end) {
                    break;
                }
                end += text[end..].chars().next().unwrap().len_utf8();
            }
            if end > start && valid(end) {
                result.push_str(&format!("<{tag}>{}</{tag}>", &text[start..end]));
                i = end + delimiter.len();
                continue;
            }
        }
        result.push(c);
        i += c.len_utf8();
    }
    result
}
fn desugar(input: &str, line: u32) -> Result<String, SyntaxError> {
    let trim = input.trim_start();
    if trim.starts_with("# ") || trim.starts_with("## ") || trim.starts_with("### ") {
        return Err(SyntaxError::new(
            "Forbidden block Markdown: Header '#' is not allowed in text lines.",
            line,
            1,
        ));
    }
    if trim.starts_with('>') {
        return Err(SyntaxError::new(
            "Forbidden block Markdown: Block quote '>' is not allowed in text lines.",
            line,
            1,
        ));
    }
    if trim.starts_with("```") {
        return Err(SyntaxError::new(
            "Forbidden block Markdown: Multi-line code block '```' is not allowed.",
            line,
            1,
        ));
    }
    if !input
        .bytes()
        .any(|byte| matches!(byte, b'\\' | b'[' | b'*' | b'_' | b'~'))
    {
        return Ok(input.into());
    }
    let mut protected = String::new();
    let mut placeholders: Vec<(char, char)> = vec![];
    let mut input = input.chars().peekable();
    let mut n = 0;
    while let Some(c) = input.next() {
        if c == '\\'
            && input
                .peek()
                .is_some_and(|x| matches!(x, '*' | '_' | '~' | '[' | ']' | '{' | '}' | '\\'))
        {
            let token = char::from_u32(0xe000 + n % 1000).unwrap();
            n += 1;
            let value = input.next().unwrap();
            if let Some((_, v)) = placeholders.iter_mut().find(|(k, _)| *k == token) {
                *v = value;
            } else {
                placeholders.push((token, value));
            }
            protected.push(token);
        } else {
            protected.push(c);
        }
    }
    let mut text = replace_ruby(&protected);
    for (d, t, s) in [
        ("**", "b", false),
        ("__", "b", false),
        ("~~", "s", false),
        ("*", "i", true),
        ("_", "i", true),
    ] {
        text = replace_markup(&text, d, t, s);
    }
    for (k, v) in placeholders {
        text = text.replace(k, &v.to_string());
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comment_boundaries_preserve_urls_escapes_and_unicode() {
        for (line, expected) in [
            (
                "中文 https://example.test/a // 尾注",
                "中文 https://example.test/a ",
            ),
            (r#""带 // 的引号"而后 // 尾注"#, r#""带 // 的引号"而后 "#),
            (r"反斜杠 \// 保留 // 尾注", r"反斜杠 \// 保留 "),
            ("汉字://host // 尾注", "汉字://host "),
            ("不合法 12://host", "不合法 12:"),
        ] {
            assert_eq!(strip_comment(line), expected);
        }
    }

    #[test]
    fn borrowed_tags_preserve_utf16_ranges_and_argument_forms() {
        let input = r#"汉😀 .标(12, 1.25, 文, key='母\'语😀', KEY=末) .cue"#;
        let (visible, tags) = trailing_tags(input).unwrap();
        assert_eq!(visible, "汉😀");
        let mark = input.find(".标").unwrap();
        let cue = input.find(".cue").unwrap();
        let column = |byte| input[..byte].encode_utf16().count() as u32 + 1;
        assert_eq!(tags[0].source_range, (0, column(mark), 0, column(cue - 1)));
        assert_eq!(
            tags[1].source_range,
            (0, column(cue), 0, column(input.len()))
        );
        assert_eq!(tags[0].name, "标");
        assert_eq!(
            tags[0].positional_args,
            [
                TagValue::Integer(12),
                TagValue::Number(1.25),
                TagValue::String("文".into())
            ]
        );
        assert_eq!(tags[0].named_args.len(), 1);
        assert_eq!(tags[0].named_args[0].1, TagValue::String("末".into()));
        assert_eq!(tags[0].duplicate_named_args, ["KEY"]);
    }

    #[test]
    fn malformed_and_escaped_suffixes_keep_their_existing_boundaries() {
        let (visible, tags) =
            trailing_tags(r#"中文 [.hidden] { .hidden } \[literal] .1 .cue"#).unwrap();
        assert_eq!(visible, r#"中文 [.hidden] { .hidden } \[literal] .1"#);
        assert_eq!(tags[0].name, "cue");
        assert!(trailing_tags(r#"正文 .cue("未结束"#).is_none());
        assert_eq!(
            parse_tags(r#".cue("未结束\"#)[0].positional_args,
            [TagValue::String("未结束\\".into())]
        );
        assert_eq!(
            strict_tags(r#".cue('母\'语😀')"#).unwrap()[0].positional_args,
            [TagValue::String("母'语😀".into())]
        );
    }
}
