use super::{
    directive_parts, item_content, legacy_guard, preprocess_recovering, split_lines, SourceLine,
};
use crate::ast::{eq_ci, utf16_len, SyntaxError};
use crate::text::RawText;
use crate::SourceEdit;

/// Suggest source edits for the retired line and option guards.
pub fn legacy_guard_edits(source: &str) -> Vec<SourceEdit> {
    if !source.contains('?') || !source.contains('{') {
        return Vec::new();
    }
    let (lines, error) = preprocess_recovering::<false>(source, &mut RawText::new(source), None);
    legacy_guard_edits_for_lines(source, &lines, error.as_ref())
}

pub(super) fn legacy_guard_edits_for_lines(
    source: &str,
    lines: &[SourceLine<'_>],
    error: Option<&SyntaxError>,
) -> Vec<SourceEdit> {
    let physical = split_lines(source);
    let truncated_indent = error.and_then(|error| {
        let next = lines.last().map_or(0, |line| last_physical_line(line) + 1);
        physical
            .get(next..error.line as usize)?
            .iter()
            .find(|text| !text.trim().is_empty() && !text.trim_start().starts_with("//"))
            .map(|text| {
                text.chars()
                    .take_while(|ch| matches!(ch, ' ' | '\t'))
                    .map(|ch| if ch == '\t' { 2 } else { 1 })
                    .sum()
            })
    });
    lines
        .iter()
        .enumerate()
        .filter_map(|(index, line)| {
            guard_edit(lines, index, line, &physical, source, truncated_indent)
        })
        .collect()
}

fn guard_edit(
    lines: &[SourceLine<'_>],
    index: usize,
    line: &SourceLine<'_>,
    physical: &[&str],
    source: &str,
    truncated_indent: Option<u32>,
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
    let menu = if marker.is_none() && rest.starts_with('#') {
        let (name, suffix) = directive_parts(rest);
        eq_ci(name, "choice")
            .then(|| choice_body(children, line.indent, suffix))
            .flatten()
    } else {
        None
    };
    let children_count = menu.as_ref().map_or_else(
        || {
            children
                .iter()
                .take_while(|child| {
                    child.indent > line.indent
                        || (marker.is_none()
                            && child.indent == line.indent
                            && child.text.starts_with('.'))
                })
                .count()
        },
        |body| body.option_indents.len(),
    );
    let following = &children[..children_count];
    if following.len() == children.len()
        && truncated_indent.is_some_and(|indent| indent > line.indent)
    {
        // The unclosed fence may be in this guard's body. A partial rewrite
        // would leave the rest of the body outside the condition.
        return None;
    }
    let last = last_physical_line(following.last().unwrap_or(line));
    let newline = line_ending(source, opening);
    let mut replacement = String::new();
    if menu.is_some() {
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
    let mut previous = opening;
    let mut logical_index = 0;
    for (i, &text) in physical[first + 1..=last].iter().enumerate() {
        let number = (first + i + 2) as u32;
        // Only the first physical line of a logical line may be reindented.
        // A continuation inside a raw fence carries literal whitespace.
        let index = following
            .get(logical_index)
            .filter(|line| line.number == number)
            .map(|_| {
                let index = logical_index;
                logical_index += 1;
                index
            });
        if let (Some(body), Some(index)) = (&menu, index) {
            if body.hoisted(index) {
                continue;
            }
        }
        replacement.push_str(line_ending(source, previous));
        previous = text;
        if let Some(index) = index {
            if let Some(body) = &menu {
                if index == body.first_option {
                    // Move the condition to the options so auxiliary tracks skip it.
                    for (i, tag) in following
                        .iter()
                        .enumerate()
                        .take(body.hoist_until)
                        .skip(index + 1)
                    {
                        if body.hoisted(i) {
                            let decorator = physical[tag.number as usize - 1];
                            replacement.push_str(decorator);
                            replacement.push_str(line_ending(source, decorator));
                        }
                    }
                    let option_indent = &text[..text.len() - text.trim_start().len()];
                    replacement.push_str(&format!("{option_indent}#if {condition}{newline}"));
                }
                let option_indent = body.option_indents[index];
                if option_indent != 0 {
                    for _ in option_indent..body.options_indent {
                        replacement.push(' ');
                    }
                }
            } else {
                replacement.push_str("  ");
            }
        }
        replacement.push_str(text);
    }
    Some(SourceEdit {
        line: line.number,
        column: 1,
        end_line: last as u32 + 1,
        end_column: utf16_len(physical[last]) + 1,
        replacement,
        notice: menu
            .filter(|body| body.has_tags)
            .map(|_| "Menu tags will also run when the condition is false."),
    })
}

fn last_physical_line(line: &SourceLine<'_>) -> usize {
    line.raw_span_ends
        .last()
        .map_or(line.number, |&(_, physical_line, _)| physical_line) as usize
        - 1
}

struct ChoiceBody {
    first_option: usize,
    hoist_until: usize,
    // Original option indentation for each logical line, or zero for menu tags.
    option_indents: Vec<u32>,
    options_indent: u32,
    has_tags: bool,
}

impl ChoiceBody {
    fn hoisted(&self, index: usize) -> bool {
        self.first_option < index && index < self.hoist_until && self.option_indents[index] == 0
    }
}

fn choice_body(lines: &[SourceLine<'_>], menu_indent: u32, suffix: &str) -> Option<ChoiceBody> {
    let mut option_indents = Vec::new();
    let mut option_indent = 0;
    let mut max_indent = 0;
    let mut first_option = None;
    let mut last_option = 0;
    let mut has_tags = false;
    for (index, line) in lines.iter().enumerate() {
        if line.indent <= menu_indent {
            has_tags |= line.indent == menu_indent && line.text.starts_with('.');
            break;
        }
        if option_indent == 0 || line.indent <= option_indent {
            if line.text.starts_with('.') {
                has_tags = true;
                option_indent = 0;
            } else if item_content(&line.text).is_some() {
                first_option.get_or_insert(index);
                last_option = index;
                option_indent = line.indent;
                max_indent = max_indent.max(option_indent);
            } else {
                break;
            }
        }
        option_indents.push(option_indent);
    }
    let first_option = first_option?;
    // Interleaved menu decorators would end the conditional's indented
    // option block. Hoist them and, when too deep, its trailing decorators.
    let hoist_until = if option_indents
        .iter()
        .zip(lines)
        .skip(last_option)
        .any(|(&indent, tag)| indent == 0 && tag.indent > lines[first_option].indent)
    {
        option_indents.len()
    } else {
        last_option
    };
    Some(ChoiceBody {
        first_option,
        hoist_until,
        option_indents,
        options_indent: max_indent + 2,
        has_tags: has_tags || crate::text::parse_tags(suffix).is_ok_and(|tags| !tags.is_empty()),
    })
}

fn line_ending<'a>(source: &'a str, text: &str) -> &'a str {
    let start = text.as_ptr() as usize - source.as_ptr() as usize;
    let tail = &source[start + text.len()..];
    // An unterminated final line inherits the immediately preceding line ending.
    let prior = if tail.is_empty() {
        &source[..start]
    } else {
        ""
    };
    if tail.starts_with("\r\n") || prior.ends_with("\r\n") {
        "\r\n"
    } else if tail.starts_with('\r') || prior.ends_with('\r') {
        "\r"
    } else {
        "\n"
    }
}
