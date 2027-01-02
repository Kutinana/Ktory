use std::borrow::Cow;

use crate::ast::*;
use crate::dotnet::{digit, letter, parse_f64, parse_i64};
pub(crate) fn name_char(c: char) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphanumeric() || c == '_'
    } else {
        letter(c) || digit(c)
    }
}

pub(crate) fn name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_' || (!c.is_ascii() && letter(c))
}

fn inline_prefix(input: &str) -> Option<(bool, usize)> {
    let (closing, prefix) = if input.starts_with("<.") {
        (false, 2)
    } else if input.starts_with("</.") {
        (true, 3)
    } else {
        return None;
    };
    input[prefix..]
        .starts_with(name_start)
        .then_some((closing, prefix))
}

pub(crate) fn inline_end(input: &str) -> Option<usize> {
    let (_, prefix) = inline_prefix(input)?;
    let mut chars = input[prefix..].char_indices();
    let mut quote = None;
    while let Some((offset, c)) = chars.next() {
        match quote {
            Some(_) if c == '\\' => {
                chars.next();
            }
            Some(open) if c == open => quote = None,
            Some(_) => {}
            None if matches!(c, '"' | '\'') => quote = Some(c),
            None if c == '>' => return Some(prefix + offset + 1),
            None if c == '<' => return None,
            None => {}
        }
    }
    None
}

pub(crate) fn find_outside_inline(input: &str, delimiter: impl Fn(char) -> bool) -> Option<usize> {
    find_text_boundary(input, delimiter, false)
}

fn find_text_boundary(
    input: &str,
    delimiter: impl Fn(char) -> bool,
    bracket_escapes: bool,
) -> Option<usize> {
    let first = input.find(&delimiter)?;
    let prefix = &input[..first];
    if !prefix.contains('<') && (!bracket_escapes || !prefix.contains('\\')) {
        return Some(first);
    }
    let mut chars = input.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        if c == '<' {
            if let Some(end) = inline_end(&input[i..]) {
                while chars.peek().is_some_and(|(offset, _)| *offset < i + end) {
                    chars.next();
                }
                continue;
            }
        }
        if bracket_escapes
            && c == '\\'
            && chars
                .peek()
                .is_some_and(|(_, next)| matches!(next, '[' | ']' | '\\'))
        {
            chars.next();
            continue;
        }
        if delimiter(c) {
            return Some(i);
        }
    }
    None
}

/// Find one label, allowing bracket text as well as bracket characters in tag arguments.
pub(crate) fn label_bounds(input: &str) -> Option<(usize, usize)> {
    let bracket = |text| find_text_boundary(text, |c| matches!(c, '[' | ']'), true);
    let start = bracket(input)?;
    if !input[start..].starts_with('[') {
        return None;
    }
    let mut offset = start + 1;
    let mut depth = 1;
    let mut first_close = None;
    while let Some(next) = bracket(&input[offset..]) {
        offset += next;
        if input[offset..].starts_with('[') {
            depth += 1;
        } else {
            depth -= 1;
            first_close.get_or_insert(offset);
            if depth == 0 {
                return Some((start, offset));
            }
        }
        offset += 1;
    }
    first_close.map(|end| (start, end))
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

/// A suffix may be plain text even when it starts with a dot. Once a
/// parameterized value opens, syntax errors must not turn it back into prose.
#[derive(Debug)]
pub(crate) struct TagError {
    pub column: u32,
    pub message: &'static str,
}

struct TagScanner<'a> {
    structured: bool,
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

    fn error(&self, message: &'static str) -> TagError {
        TagError {
            column: self.column,
            message,
        }
    }

    // Read tokens up to the first delimiter in their own scope. Only call
    // this recursively for a recognized value, and never at the second level.
    fn arguments(&mut self, tag: &mut Tag, strict: bool, inner: bool) -> Result<bool, TagError> {
        let mut need_value = false;
        // Preserve the legacy scalar scanner's tolerance, but enforce
        // separators throughout a parameterized argument list.
        let mut bad_separator = false;
        // A later argument may be the first structured value. Retain the
        // first malformed scalar's UTF-16 position until the list is known.
        let mut bad_value = None;
        loop {
            self.take_while(is_ws);
            let Some(start) = self.peek() else {
                if self.structured {
                    return Err(self.error("Missing ')' in parameterized argument list."));
                }
                return Ok(!strict);
            };
            if start == ')' {
                if let (true, Some(error)) = (self.structured, bad_value) {
                    return Err(error);
                }
                if self.structured && (need_value || bad_separator) {
                    return Err(self.error("Invalid argument separator."));
                }
                self.advance(start);
                return Ok(true);
            }
            if start == ',' {
                bad_separator = true;
                self.advance(start);
                continue;
            }

            let column = self.column;
            let mut key = "";
            let value = loop {
                if let Some(quote @ ('"' | '\'')) = self.peek() {
                    if let Some(value) = self.read_string(quote, strict || self.structured) {
                        break value;
                    }
                    if self.structured {
                        return Err(
                            self.error("Unterminated string in parameterized argument list.")
                        );
                    }
                    return Ok(false);
                }
                let token = self.take_while(|c| {
                    !matches!(c, '(' | ')' | ',') && !(key.is_empty() && matches!(c, '=' | ':'))
                });
                match self.peek() {
                    Some('(') => {
                        if inner {
                            return Err(
                                self.error("A parameterized value accepts only scalar arguments.")
                            );
                        }
                        if !valid_value_name(token) {
                            return Err(self.error("Invalid parameterized value name."));
                        }
                        self.structured = true;
                        self.advance('(');
                        let mut nested = Tag::default();
                        self.arguments(&mut nested, true, true)?;
                        break TagValue::Parameterized(Box::new(ParameterizedValue {
                            name: token.into(),
                            positional_args: nested.positional_args,
                            named_args: nested.named_args,
                        }));
                    }
                    Some(sep @ ('=' | ':')) => {
                        key = token.trim();
                        if key.is_empty() || (inner && !valid_value_name(key)) {
                            return Err(self.error("Invalid argument name."));
                        }
                        self.advance(sep);
                        self.take_while(is_ws);
                    }
                    _ => {
                        let token = token.trim();
                        if token.is_empty() || token.contains('=') {
                            bad_value.get_or_insert_with(|| {
                                self.error("Invalid value. Quote strings containing '='.")
                            });
                        }
                        let value = scalar(token);
                        if inner && matches!(value, TagValue::Number(n) if !n.is_finite()) {
                            return Err(
                                self.error("A parameterized value requires finite numbers.")
                            );
                        }
                        break value;
                    }
                }
            };
            if key.is_empty() {
                tag.positional_args.push(value);
            } else {
                if get_ci(&tag.named_args, key).is_some() {
                    if inner {
                        return Err(TagError {
                            column,
                            message: "Repeated named argument in parameterized value.",
                        });
                    }
                    tag.duplicate_named_args.push(key.into());
                }
                set_ci(&mut tag.named_args, key.into(), value);
            }
            self.take_while(is_ws);
            need_value = self.peek() == Some(',');
            if need_value {
                self.advance(',');
            } else if self.peek() != Some(')') {
                bad_separator = true;
            }
        }
    }
}

fn col(chars: &[char], i: usize) -> u32 {
    chars[..i].iter().map(|c| c.len_utf16() as u32).sum::<u32>() + 1
}
fn tags(input: &str, column: u32, strict: bool) -> Result<Option<Vec<Tag>>, TagError> {
    let mut scanner = TagScanner {
        structured: false,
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
            if scanner.structured {
                return Err(scanner.error("Expected a decorator after parameterized value."));
            }
            if strict {
                return Ok(None);
            }
            continue;
        }
        if (strict || scanner.structured) && !scanner.peek().is_some_and(name_start) {
            if scanner.structured {
                return Err(scanner.error("Expected a decorator name."));
            }
            return Ok(None);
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
            if !scanner.arguments(&mut tag, strict, false)? {
                return Ok(None);
            }
        }
        tag.source_range = (0, start_column, 0, scanner.column);
        result.push(tag);
    }
    if strict && result.is_empty() {
        Ok(None)
    } else {
        Ok(Some(result))
    }
}
pub(crate) fn parse_tags(input: &str) -> Result<Vec<Tag>, TagError> {
    Ok(tags(input, 1, false)?.unwrap_or_default())
}
pub(crate) fn strict_tags(input: &str) -> Result<Option<Vec<Tag>>, TagError> {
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
    let mut quote = None;
    let mut depth = 0_u32;
    let mut chars = s.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            _ if quote == Some(c) => quote = None,
            _ if quote.is_some() => {}
            '"' => quote = Some(c),
            '(' if depth > 0 || s[..i].trim_end_matches(name_char).ends_with('.') => depth += 1,
            ')' => depth = depth.saturating_sub(1),
            '\'' if depth > 0 && s[..i].trim_end().ends_with(['(', ',', '=', ':']) => {
                quote = Some(c)
            }
            '<' => {
                if let Some(end) = inline_end(&s[i..]) {
                    while chars.peek().is_some_and(|(offset, _)| *offset < i + end) {
                        chars.next();
                    }
                }
            }
            '/' if chars.peek().is_some_and(|&(_, next)| next == '/') => {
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
pub(crate) fn trailing_tags(s: &str) -> Result<Option<(&str, Vec<Tag>)>, TagError> {
    if !s.contains('.') {
        return Ok(None);
    }
    let mut chars = s.char_indices().peekable();
    let mut after_space = true;
    let (mut quote, mut bracket, mut brace) = (false, 0u32, 0u32);
    while let Some((i, c)) = chars.next() {
        match c {
            '\\' => {
                after_space = chars.next().is_some_and(|(_, escaped)| is_ws(escaped));
                continue;
            }
            '"' => quote = !quote,
            '<' => {
                if let Some(end) = inline_end(&s[i..]) {
                    while chars.peek().is_some_and(|(offset, _)| *offset < i + end) {
                        chars.next();
                    }
                }
            }
            _ if quote => {}
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            '{' => brace += 1,
            '}' => brace = brace.saturating_sub(1),
            '.' if bracket == 0 && brace == 0 && after_space => {
                if let Some(found) = tags(&s[i..], utf16_len(&s[..i]) + 1, true)? {
                    return Ok(Some((s[..i].trim_end(), found)));
                }
            }
            _ => {}
        }
        after_space = is_ws(c);
    }
    Ok(None)
}
pub(crate) struct RawText<'a> {
    source: &'a str,
    prefix: String,
    literals: Vec<RawLiteral<'a>>,
}
struct RawLiteral<'a> {
    content: String,
    source: &'a str,
}
pub(crate) type RawSpanEnds = Vec<(u32, u32, u32)>;
impl<'a> RawText<'a> {
    pub(crate) fn new(source: &'a str) -> Self {
        let mut prefix = "\u{f000}raw".to_string();
        while source.contains(&prefix) {
            prefix.push('x');
        }
        Self {
            source,
            prefix,
            literals: vec![],
        }
    }
    pub(crate) fn protect_line(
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
            if ch == '<' && matches!(c.get(i + 1), Some('.' | '/')) {
                let suffix: String = c[i..].iter().collect();
                if let Some(end) = inline_end(&suffix) {
                    out.push_str(&suffix[..end]);
                    i += suffix[..end].chars().count();
                    continue;
                }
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
                    .filter(|suffix| matches!(strict_tags(suffix), Ok(Some(_))))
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
            let source_start = self.byte_offset(line, &c[..i]);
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
            let source_end = self.byte_offset(line, &c[..i]);
            self.literals.push(RawLiteral {
                content: normalize_block(&literal),
                source: &self.source[source_start..source_end],
            });
        }
        Ok((Cow::Owned(out), spans))
    }

    fn byte_offset(&self, line: &str, prefix: &[char]) -> usize {
        let start = line.as_ptr() as usize - self.source.as_ptr() as usize;
        start + prefix.iter().map(|c| c.len_utf8()).sum::<usize>()
    }
    pub(crate) fn segments(
        &self,
        text: &str,
        locate: impl Fn(u32) -> (u32, u32),
        script: &mut Script,
    ) -> Result<(String, Option<Vec<TextSegment>>), SyntaxError> {
        if text.starts_with('#')
            && ["# ", "## ", "### "]
                .iter()
                .any(|prefix| text.starts_with(prefix))
        {
            let (line, _) = locate(0);
            return Err(SyntaxError::new(
                "Forbidden block Markdown: Header '#' is not allowed in text lines.",
                line,
                1,
            ));
        }
        if !text.contains('<') && (self.literals.is_empty() || !text.contains(&self.prefix)) {
            return Ok((decode_text(text), None));
        }
        let mut pieces = Vec::new();
        let mut content = String::new();
        let mut open = Vec::<(&str, (u32, u32))>::new();
        let mut start = 0;
        let mut chars = text.char_indices().peekable();
        let mut has_tags = false;
        while let Some((i, c)) = chars.next() {
            if c == '\\' {
                chars.next();
                continue;
            }
            if c != '<' {
                continue;
            }
            let suffix = &text[i..];
            let Some((closing, prefix)) = inline_prefix(suffix) else {
                continue;
            };
            let offset = utf16_len(&text[..i]);
            let location @ (line, column) = locate(offset);
            let error = |message| SyntaxError::new(message, line, column);
            let end = inline_end(suffix).ok_or_else(|| error("Unterminated inline tag.".into()))?;
            let inner = &suffix[prefix..end - 1];
            let args_start = inner.find(|c| !name_char(c)).unwrap_or(inner.len());
            let (name, args) = inner.split_at(args_start);
            let (canonical, paired) = crate::validator::inline_tag(name, location)?;
            if start < i {
                self.append_text(&text[start..i], &mut pieces, &mut content);
            }
            if closing {
                if !args.is_empty() {
                    return Err(error(format!(
                        "Inline closing tag '</.{name}>' cannot take arguments."
                    )));
                }
                if !paired {
                    return Err(error(format!(
                        "Inline tag '<.{name}>' is single-point and cannot be closed."
                    )));
                }
                let Some((expected, (opening_line, opening_column))) = open.pop() else {
                    return Err(error(format!(
                        "Inline closing tag '</.{name}>' has no opening tag."
                    )));
                };
                if !eq_ci(name, expected) {
                    return Err(error(format!(
                        "Inline closing tag '</.{name}>' crosses '<.{expected}>' opened at line {opening_line}, column {opening_column}."
                    )));
                }
                pieces.push(TextSegment::EndTag {
                    name: canonical.into(),
                });
            } else {
                let mut tag = Tag {
                    name: canonical.into(),
                    ..Default::default()
                };
                if !args.is_empty() {
                    let Some(arguments) = args.strip_prefix('(') else {
                        return Err(error(format!(
                            "Invalid arguments in inline tag '<.{name}>'."
                        )));
                    };
                    let mut scanner = TagScanner {
                        structured: false,
                        input: arguments,
                        byte: 0,
                        column: 0,
                    };
                    if !matches!(scanner.arguments(&mut tag, true, false), Ok(true))
                        || scanner.byte != arguments.len()
                    {
                        return Err(error(format!(
                            "Invalid arguments in inline tag '<.{name}>'."
                        )));
                    }
                }
                let (last_line, last_column) = locate(offset + utf16_len(&suffix[..end]) - 1);
                tag.source_range = (line, column, last_line, last_column + 1);
                crate::validator::inline_arguments(&tag, canonical, location)?;
                pieces.push(TextSegment::Tag(script.add_tag(tag)));
                if paired {
                    open.push((name, location));
                }
            }
            start = i + end;
            while chars.peek().is_some_and(|(next, _)| *next < start) {
                chars.next();
            }
            has_tags = true;
        }
        if let Some((name, (line, column))) = open.pop() {
            return Err(SyntaxError::new(
                format!("Unclosed inline tag '<.{name}>'. Expected '</.{name}>'."),
                line,
                column,
            ));
        }
        let has_literal = self.append_text(&text[start..], &mut pieces, &mut content);
        Ok((content, (has_tags || has_literal).then_some(pieces)))
    }

    fn append_text(&self, text: &str, pieces: &mut Vec<TextSegment>, content: &mut String) -> bool {
        let mut had_literal = false;
        let mut cursor = 0;
        while let Some(start) = text[cursor..].find(&self.prefix) {
            let start = cursor + start;
            let end = start + text[start..].find('\u{f001}').expect("protected span");
            let id: usize = text[start + self.prefix.len()..end]
                .parse()
                .expect("protected span id");
            append_decoded(&text[cursor..start], pieces, content);
            content.push_str(&self.literals[id].content);
            pieces.push(TextSegment::Text {
                content: self.literals[id].content.clone(),
                is_literal: true,
            });
            cursor = end + '\u{f001}'.len_utf8();
            had_literal = true;
        }
        append_decoded(&text[cursor..], pieces, content) || had_literal
    }

    pub(crate) fn restore_spelling(&self, text: &str) -> String {
        let mut restored = String::new();
        let mut rest = text;
        while let Some(start) = rest.find(&self.prefix) {
            let end = start + rest[start..].find('\u{f001}').expect("protected span");
            let id: usize = rest[start + self.prefix.len()..end]
                .parse()
                .expect("protected span id");
            restored.push_str(&rest[..start]);
            restored.push_str(self.literals[id].source);
            rest = &rest[end + '\u{f001}'.len_utf8()..];
        }
        restored.push_str(rest);
        restored
    }
}
fn append_decoded(text: &str, pieces: &mut Vec<TextSegment>, content: &mut String) -> bool {
    let mut start = 0;
    if text.contains("\\<") {
        let mut chars = text.char_indices();
        while let Some((offset, ch)) = chars.next() {
            if ch == '\\' && chars.next().is_some_and(|(_, next)| next == '<') {
                push_text(decode_text(&text[start..offset]), false, pieces, content);
                push_text("<".into(), true, pieces, content);
                start = offset + 2;
            }
        }
    }
    push_text(decode_text(&text[start..]), false, pieces, content);
    start > 0
}

fn push_text(text: String, is_literal: bool, pieces: &mut Vec<TextSegment>, content: &mut String) {
    if !text.is_empty() {
        content.push_str(&text);
        pieces.push(TextSegment::Text {
            content: text,
            is_literal,
        });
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
pub(crate) fn decode_text(input: &str) -> String {
    if !input.contains('\\') {
        return input.into();
    }
    let mut output = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\'
            && chars
                .peek()
                .is_some_and(|x| matches!(x, '*' | '_' | '~' | '[' | ']' | '{' | '}' | '\\' | '<'))
        {
            output.push(chars.next().unwrap());
        } else {
            output.push(c);
        }
    }
    output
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
        let (visible, tags) = trailing_tags(input).unwrap().unwrap();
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
        let (visible, tags) = trailing_tags(r#"中文 [.hidden] { .hidden } \[literal] .1 .cue"#)
            .unwrap()
            .unwrap();
        assert_eq!(visible, r#"中文 [.hidden] { .hidden } \[literal] .1"#);
        assert_eq!(tags[0].name, "cue");
        assert!(trailing_tags(r#"正文 .cue("未结束"#).unwrap().is_none());
        assert_eq!(
            parse_tags(r#".cue("未结束\"#).unwrap()[0].positional_args,
            [TagValue::String("未结束\\".into())]
        );
        assert_eq!(
            strict_tags(r#".cue('母\'语😀')"#).unwrap().unwrap()[0].positional_args,
            [TagValue::String("母'语😀".into())]
        );
    }
}
