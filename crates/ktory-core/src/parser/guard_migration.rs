use super::{item_content, legacy_guard, preprocess, split_lines, SourceLine};
use crate::ast::{eq_ci, utf16_len};
use crate::text::RawText;
use crate::SourceEdit;

/// Suggest source edits for the retired line and option guards.
pub fn legacy_guard_edits(source: &str) -> Vec<SourceEdit> {
    if !source.contains('?') || !source.contains('{') {
        return Vec::new();
    }
    let Ok(lines) = preprocess(source, &mut RawText::new(source)) else {
        return Vec::new();
    };
    let physical = split_lines(source);
    lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| guard_edit(&lines, index, line, &physical, source))
        .collect()
}

fn guard_edit(
    lines: &[SourceLine<'_>],
    index: usize,
    line: &SourceLine<'_>,
    physical: &[&str],
    source: &str,
) -> Option<SourceEdit> {
    let text = &line.text;
    let (marker, guard) = item_content(text)
        .map(|(marker, content, _)| (Some(marker), content))
        .unwrap_or((None, text));
    let (condition, rest, _) = legacy_guard(guard)?;
    let condition = condition.trim();
    if condition.is_empty() {
        return None;
    }

    let first = line.number as usize - 1;
    let opening = physical[first];
    let prefix = opening.trim_start();
    let indent = &opening[..opening.len() - prefix.len()];
    let rest_offset = text.len() - rest.len();
    let remainder = opening.get(indent.len() + rest_offset..)?;
    let children = &lines[index + 1..];
    let children_count = children
        .iter()
        .take_while(|child| {
            child.indent > line.indent
                || (marker.is_none() && child.indent == line.indent && child.text.starts_with('.'))
        })
        .count();
    let following = &children[..children_count];
    let last_logical = following.last().unwrap_or(line);
    let last = last_logical.raw_span_ends.last().map_or(
        last_logical.number as usize - 1,
        |&(_, physical_line, _)| physical_line as usize - 1,
    );
    let newline = line_ending(source, opening);
    let guarded_menu = following
        .iter()
        .find(|child| !child.text.starts_with('.'))
        .filter(|child| eq_ci(rest.trim(), "#choice") && item_content(&child.text).is_some());

    let mut replacement = String::new();
    if guarded_menu.is_some() {
        replacement.push_str(indent);
    } else {
        replacement.push_str(&format!("{indent}#if {condition}{newline}{indent}  "));
        if let Some(marker) = marker {
            replacement.push(marker);
            replacement.push(' ');
        } else if rest.is_empty() || rest.starts_with("->") || rest.starts_with("=>") {
            // An empty guarded text step was a manual beat. A guarded arrow was text.
            replacement.push_str(": ");
        }
    }
    replacement.push_str(remainder);
    for (i, text) in physical[first + 1..=last].iter().enumerate() {
        let number = (first + i + 2) as u32;
        replacement.push_str(line_ending(source, physical[number as usize - 2]));
        if let Some(option) = guarded_menu.filter(|option| number == option.number) {
            // Move a bare menu's condition to its options so auxiliary tracks skip it.
            let indent = &text[..text.len() - text.trim_start().len()];
            debug_assert_eq!(number, option.number);
            replacement.push_str(&format!("{indent}#if {condition}{newline}"));
        }
        if guarded_menu.is_none_or(|option| number >= option.number)
            && is_logical_line(following, number)
        {
            replacement.push_str("  ");
        }
        replacement.push_str(text);
    }
    Some(SourceEdit {
        line: line.number,
        column: 1,
        end_line: last as u32 + 1,
        end_column: utf16_len(physical[last]) + 1,
        replacement,
    })
}

fn is_logical_line(lines: &[SourceLine<'_>], number: u32) -> bool {
    // A physical line within a fence carries literal whitespace.
    lines
        .binary_search_by_key(&number, |line| line.number)
        .is_ok()
}

fn line_ending<'a>(source: &'a str, text: &str) -> &'a str {
    let end = text.as_ptr() as usize - source.as_ptr() as usize + text.len();
    let tail = &source[end..];
    if tail.starts_with("\r\n") {
        "\r\n"
    } else if tail.starts_with('\r') {
        "\r"
    } else {
        "\n"
    }
}
