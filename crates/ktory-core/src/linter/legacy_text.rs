//! Recognizes retired authoring sugar for lint and one-time source migration.

use crate::text::{decode_text, inline_end, RawText};
use crate::SourceEdit;
use std::ops::Range;

const STYLES: [(&str, &str); 5] = [
    ("**", "b"),
    ("__", "b"),
    ("~~", "s"),
    ("*", "i"),
    ("_", "i"),
];

pub(crate) fn append_edits(
    input: &str,
    raw: &RawText<'_>,
    locate: impl Fn(usize) -> (u32, u32),
    edits: &mut Vec<SourceEdit>,
) {
    for (span, replacement) in rewrites(input) {
        let (line, column) = locate(span.start);
        let (end_line, end_column) = locate(span.end);
        edits.push(SourceEdit {
            line,
            column,
            end_line,
            end_column,
            replacement: raw.restore_spelling(&replacement),
            notice: None,
        });
    }
}

#[cfg(feature = "incremental-lint")]
pub(crate) fn might_have_markup(input: &str) -> bool {
    if !input.contains(['*', '_', '~', '[']) {
        return false;
    }
    !rewrites(input).is_empty()
}

fn rewrites(input: &str) -> Vec<(Range<usize>, String)> {
    if !input.contains(['*', '_', '~', '[']) {
        return Vec::new();
    }
    let mut results = Vec::new();
    let mut i = 0;
    while i < input.len() {
        if let Some(end) = skip_token(input, i) {
            i = end;
            continue;
        }
        if let Some(rewrite) = ruby(input, i).or_else(|| style(input, i)) {
            i = rewrite.0.end;
            results.push(rewrite);
            continue;
        }
        i += input[i..].chars().next().unwrap().len_utf8();
    }
    results
}

fn skip_token(input: &str, i: usize) -> Option<usize> {
    let text = &input[i..];
    if let Some(escaped) = text.strip_prefix('\\').and_then(|tail| tail.chars().next()) {
        return Some(i + 1 + escaped.len_utf8());
    }
    if let Some(end) = inline_end(text) {
        return Some(i + end);
    }
    if let Some(tail) = text.strip_prefix('<') {
        let name = tail.strip_prefix('/').unwrap_or(tail);
        if name.starts_with(|c: char| c.is_ascii_alphabetic()) {
            return text.find('>').map(|end| i + end + 1);
        }
    }
    None
}

fn ruby(input: &str, start: usize) -> Option<(Range<usize>, String)> {
    let rest = input[start..].strip_prefix('[')?;
    let base_end = unescaped_delimiter(rest, &['[', ']', '\r', '\n'])?;
    if base_end == 0 {
        return None;
    }
    let reading = rest[base_end..].strip_prefix("]{")?;
    let reading_end = unescaped_delimiter(reading, &['{', '}', '\r', '\n'])?;
    if reading_end == 0 || !reading[reading_end..].starts_with('}') {
        return None;
    }
    let reading_text = decode_text(&reading[..reading_end])
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    let body = rewrite_nested(&rest[..base_end]);
    let end = start + 1 + base_end + 2 + reading_end + 1;
    Some((
        start..end,
        format!("<.ruby(\"{reading_text}\")>{body}</.ruby>"),
    ))
}

fn unescaped_delimiter(input: &str, delimiters: &[char]) -> Option<usize> {
    let mut chars = input.char_indices();
    while let Some((i, c)) = chars.next() {
        if c == '\\' {
            chars.next();
        } else if delimiters.contains(&c) {
            return Some(i);
        }
    }
    None
}

fn style(input: &str, start: usize) -> Option<(Range<usize>, String)> {
    for (delimiter, name) in STYLES {
        if !style_boundary(input, start, delimiter, true) {
            continue;
        }
        let body_start = start + delimiter.len();
        let mut end = body_start;
        while end < input.len() && !input[end..].starts_with('\n') {
            if let Some(next) = skip_token(input, end) {
                end = next;
                continue;
            }
            if end > body_start && style_boundary(input, end, delimiter, false) {
                let body = rewrite_nested(&input[body_start..end]);
                return Some((
                    start..end + delimiter.len(),
                    format!("<.{name}>{body}</.{name}>"),
                ));
            }
            end += input[end..].chars().next().unwrap().len_utf8();
        }
    }
    None
}

fn style_boundary(input: &str, start: usize, delimiter: &str, opening: bool) -> bool {
    let Some(rest) = input[start..].strip_prefix(delimiter) else {
        return false;
    };
    let before = input[..start].chars().next_back();
    let after = rest.chars().next();
    let marker = delimiter.chars().next().unwrap();
    if before == Some(marker) || after == Some(marker) {
        return false;
    }
    let internal = if opening { after } else { before };
    if delimiter.len() == 1 && internal.is_none_or(char::is_whitespace) {
        return false;
    }
    // Punctuation inside ASCII identifiers and expressions such as 2*3*4
    // is ambiguous. Leave it untouched by the automatic migration.
    !(before.is_some_and(|c| c.is_ascii_alphanumeric())
        && after.is_some_and(|c| c.is_ascii_alphanumeric()))
}

fn rewrite_nested(input: &str) -> String {
    let mut output = String::new();
    let mut start = 0;
    for (range, replacement) in rewrites(input) {
        output.push_str(&input[start..range.start]);
        output.push_str(&replacement);
        start = range.end;
    }
    output.push_str(&input[start..]);
    output
}

#[cfg(test)]
mod tests {
    #[test]
    fn migration_keeps_raw_fence_bytes_and_maps_utf16_columns() {
        let source = ": 😀 **left '''\r\n  *raw* \\<.wait>\r\n'''  right**\r\n";
        let edits = crate::legacy_text_edits(source);
        let [edit] = edits.as_slice() else {
            panic!("Expected one edit, got {edits:?}.");
        };
        assert_eq!(
            (edit.line, edit.column, edit.end_line, edit.end_column),
            (1, 6, 3, 13)
        );
        assert_eq!(
            edit.replacement,
            "<.b>left '''\r\n  *raw* \\<.wait>\r\n'''  right</.b>"
        );
    }
}
