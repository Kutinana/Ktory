use crate::ast::*;

use crate::dotnet::{digit, letter, parse_f64, parse_i64};
fn name_char(c: char) -> bool {
    letter(c) || digit(c) || c == '_'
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

fn read_string(chars: &[char], i: &mut usize, strict: bool) -> Option<TagValue> {
    let q = chars[*i];
    *i += 1;
    let mut s = String::new();
    while *i < chars.len() {
        let c = chars[*i];
        *i += 1;
        if c == '\\' && *i < chars.len() {
            s.push(chars[*i]);
            *i += 1;
            continue;
        }
        if c == q {
            return Some(TagValue::String(s));
        }
        s.push(c);
    }
    (!strict).then_some(TagValue::String(s))
}
fn read_until(chars: &[char], i: &mut usize, delims: &str) -> String {
    let start = *i;
    while *i < chars.len() && !delims.contains(chars[*i]) {
        *i += 1;
    }
    chars[start..*i]
        .iter()
        .collect::<String>()
        .trim()
        .to_owned()
}
fn skip_comma(chars: &[char], i: &mut usize) {
    while *i < chars.len() && (is_ws(chars[*i]) || chars[*i] == ',') {
        *i += 1;
    }
}
fn parse_arguments(chars: &[char], i: &mut usize, tag: &mut Tag, strict: bool) -> Option<()> {
    while *i < chars.len() && chars[*i] != ')' {
        skip_comma(chars, i);
        if *i >= chars.len() || chars[*i] == ')' {
            break;
        }
        let mut key = String::new();
        let val = if matches!(chars[*i], '"' | '\'') {
            read_string(chars, i, strict)?
        } else {
            let token = read_until(chars, i, "=:,)");
            if *i < chars.len() && matches!(chars[*i], '=' | ':') {
                key = token;
                *i += 1;
                while *i < chars.len() && is_ws(chars[*i]) {
                    *i += 1;
                }
                if *i < chars.len() && matches!(chars[*i], '"' | '\'') {
                    read_string(chars, i, strict)?
                } else {
                    scalar(&read_until(chars, i, ",)"))
                }
            } else {
                scalar(&token)
            }
        };
        if key.is_empty() {
            tag.positional_args.push(val);
        } else {
            if get_ci(&tag.named_args, &key).is_some() {
                tag.duplicate_named_args.push(key.clone());
            }
            set_ci(&mut tag.named_args, key, val);
        }
        skip_comma(chars, i);
    }
    if *i < chars.len() && chars[*i] == ')' {
        *i += 1;
        Some(())
    } else {
        (!strict).then_some(())
    }
}
fn col(chars: &[char], i: usize) -> u32 {
    chars[..i].iter().map(|c| c.len_utf16() as u32).sum::<u32>() + 1
}
fn tags(input: &str, start: usize, strict: bool) -> Option<Vec<Tag>> {
    let chars: Vec<_> = input.chars().collect();
    let mut i = start;
    let mut result = vec![];
    while i < chars.len() {
        while i < chars.len() && is_ws(chars[i]) {
            i += 1;
        }
        if i >= chars.len() {
            break;
        }
        if chars[i] != '.' {
            if strict {
                return None;
            }
            i += 1;
            continue;
        }
        let st = i;
        i += 1;
        if i >= chars.len() {
            if strict {
                return None;
            }
            break;
        }
        if strict && !letter(chars[i]) && chars[i] != '_' {
            return None;
        }
        let nm = i;
        while i < chars.len() && name_char(chars[i]) {
            i += 1;
        }
        if i == nm {
            continue;
        }
        let mut tag = Tag {
            name: chars[nm..i].iter().collect(),
            ..Default::default()
        };
        if i < chars.len() && chars[i] == '(' {
            i += 1;
            parse_arguments(&chars, &mut i, &mut tag, strict)?;
        }
        tag.source_range = (0, col(&chars, st), 0, col(&chars, i));
        result.push(tag);
    }
    if strict && result.is_empty() {
        None
    } else {
        Some(result)
    }
}
pub(crate) fn parse_tags(input: &str) -> Vec<Tag> {
    tags(input, 0, false).unwrap_or_default()
}
pub(crate) fn strict_tags(input: &str) -> Option<Vec<Tag>> {
    tags(input, 0, true)
}

fn is_uri(chars: &[char], slash: usize) -> bool {
    if slash <= 1 || chars[slash - 1] != ':' {
        return false;
    }
    let mut p = slash - 1;
    while p > 0
        && (letter(chars[p - 1]) || digit(chars[p - 1]) || matches!(chars[p - 1], '+' | '-' | '.'))
    {
        p -= 1;
    }
    p < slash - 1 && letter(chars[p])
}
pub(crate) fn strip_comment(s: &str) -> String {
    let mut quote = false;
    let c: Vec<_> = s.chars().collect();
    let mut i = 0;
    while i + 1 < c.len() {
        match c[i] {
            '\\' => {
                i += 2;
                continue;
            }
            '"' => quote = !quote,
            '/' if !quote && c[i + 1] == '/' => {
                if !is_uri(&c, i) {
                    return c[..i].iter().collect();
                }
                i += 2;
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    s.into()
}
pub(crate) fn trailing_tags(s: &str) -> Option<(String, Vec<Tag>)> {
    let c: Vec<_> = s.chars().collect();
    let mut i = 0;
    let (mut quote, mut bracket, mut brace) = (false, 0u32, 0u32);
    while i < c.len() {
        match c[i] {
            '\\' if i + 1 < c.len() => {
                i += 2;
                continue;
            }
            '"' => quote = !quote,
            _ if quote => {}
            '[' => bracket += 1,
            ']' => bracket = bracket.saturating_sub(1),
            '{' => brace += 1,
            '}' => brace = brace.saturating_sub(1),
            '.' if bracket == 0 && brace == 0 && (i == 0 || is_ws(c[i - 1])) => {
                if let Some(found) = tags(s, i, true) {
                    return Some((c[..i].iter().collect::<String>().trim_end().into(), found));
                }
            }
            _ => {}
        }
        i += 1;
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
    ) -> Result<(String, RawSpanEnds), SyntaxError> {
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
                if !is_uri(&c, i) {
                    break;
                }
                out.push_str("//");
                i += 2;
                continue;
            }
            if !quoted && ch == '.' && (i == 0 || is_ws(c[i - 1])) {
                let stripped = strip_comment(line);
                if tags(&stripped, i, true).is_some() {
                    out.extend(stripped.chars().skip(i));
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
        Ok((out, spans))
    }
    pub(crate) fn desugar(
        &self,
        text: &str,
        line: u32,
    ) -> Result<(String, Option<Vec<TextSegment>>), SyntaxError> {
        let text = desugar(text, line)?;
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
