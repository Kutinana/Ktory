use crate::ast::{
    eq_ci, FlowType, Script, SectionIndex, StepId, StepKind, SyntaxError, Tag, TagId, TagValue,
    TextSegment,
};
use crate::project::ProjectContext;
use crate::{DiagnosticAction, DiagnosticCode, DiagnosticParams};
use std::collections::HashSet;

type Result<T> = std::result::Result<T, SyntaxError>;
fn error(line: u32, message: impl Into<String>) -> SyntaxError {
    SyntaxError::new(message, line, 1)
}
fn tag_error(tag: &Tag, line: u32, message: impl AsRef<str>) -> SyntaxError {
    error(line, format!(".{} {}.", tag.name, message.as_ref()))
}

fn named<'a>(tag: &'a Tag, key: &str) -> Option<&'a TagValue> {
    tag.named_args
        .iter()
        .find(|(k, _)| eq_ci(k, key))
        .map(|(_, v)| v)
}

fn normalize(tag: &mut Tag, line: u32, pos: Option<&str>, others: &[&str]) -> Result<()> {
    if let Some(name) = tag.duplicate_named_args.first() {
        return Err(tag_error(tag, line, format!("repeats argument '{name}'")));
    }
    let positional = if tag.positional_args.is_empty() {
        None
    } else {
        let Some(p) = pos else {
            return Err(tag_error(tag, line, "does not accept positional arguments"));
        };
        if tag.positional_args.len() > 1 {
            return Err(tag_error(
                tag,
                line,
                format!("accepts only one positional argument ('{p}')"),
            ));
        }
        Some(p)
    };
    for (key, _) in &tag.named_args {
        if positional.is_some_and(|p| eq_ci(p, key)) {
            return Err(tag_error(
                tag,
                line,
                format!("repeats argument '{}'", positional.unwrap()),
            ));
        }
        if !pos.is_some_and(|p| eq_ci(p, key)) && !others.iter().any(|p| eq_ci(p, key)) {
            return Err(tag_error(
                tag,
                line,
                format!("does not accept argument '{key}'"),
            ));
        }
    }
    if let Some(p) = positional {
        tag.named_args
            .push((p.into(), tag.positional_args.remove(0)));
    }
    Ok(())
}

fn number(
    tag: &Tag,
    key: &str,
    line: u32,
    required: bool,
    nonnegative: bool,
) -> Result<Option<f64>> {
    let Some(v) = named(tag, key) else {
        return if required {
            Err(tag_error(tag, line, format!("requires '{key}'")))
        } else {
            Ok(None)
        };
    };
    let n = match v {
        TagValue::Integer(i) => *i as f64,
        TagValue::Number(n) => *n,
        _ => {
            return Err(tag_error(
                tag,
                line,
                format!("requires '{key}' to be a finite number"),
            ));
        }
    };
    if !n.is_finite() || (nonnegative && n < 0.0) {
        return Err(tag_error(
            tag,
            line,
            format!(
                "requires '{key}' to be a finite {}number",
                if nonnegative { "non-negative " } else { "" }
            ),
        ));
    }
    Ok(Some(n))
}

fn string(
    tag: &Tag,
    key: &str,
    line: u32,
    required: bool,
    allow_empty: bool,
) -> Result<Option<String>> {
    let Some(v) = named(tag, key) else {
        return if required {
            Err(tag_error(tag, line, format!("requires '{key}'")))
        } else {
            Ok(None)
        };
    };
    match v {
        TagValue::String(s) if allow_empty || !s.trim().is_empty() => Ok(Some(s.clone())),
        _ => Err(tag_error(
            tag,
            line,
            format!(
                "requires '{key}' to be a {}string",
                if allow_empty { "" } else { "non-empty " }
            ),
        )),
    }
}

pub(crate) fn inline_tag(name: &str, (line, column): (u32, u32)) -> Result<(&'static str, bool)> {
    if eq_ci(name, "wait") {
        Ok(("wait", false))
    } else if eq_ci(name, "b") || eq_ci(name, "strong") {
        Ok(("b", true))
    } else if eq_ci(name, "i") || eq_ci(name, "em") {
        Ok(("i", true))
    } else if eq_ci(name, "s") || eq_ci(name, "del") || eq_ci(name, "delete") {
        Ok(("s", true))
    } else if eq_ci(name, "ruby") {
        Ok(("ruby", true))
    } else {
        Err(SyntaxError::new(
            format!("Unknown inline tag '<.{name}>'."),
            line,
            column,
        ))
    }
}

pub(crate) fn inline_arguments(
    tag: &Tag,
    canonical: &str,
    (line, column): (u32, u32),
) -> Result<()> {
    let mut normalized = tag.clone();
    let result = match canonical {
        "wait" => normalize(&mut normalized, line, Some("seconds"), &[])
            .and_then(|_| number(&normalized, "seconds", line, true, true))
            .map(|_| ()),
        "ruby" => normalize(&mut normalized, line, Some("text"), &[])
            .and_then(|_| string(&normalized, "text", line, true, true))
            .map(|_| ()),
        _ => normalize(&mut normalized, line, None, &[]),
    };
    result.map_err(|error| {
        let rendered_name = format!(".{} ", tag.name);
        let guidance = match canonical {
            "wait" => " Write a finite non-negative duration such as '<.wait(0.3)>'.",
            "ruby" => " Supply one annotation such as '<.ruby(\"reading\")>'.",
            _ => "",
        };
        SyntaxError::new(
            format!(
                "Inline tag '<.{canonical}>' {}{guidance}",
                error.message.trim_start_matches(&rendered_name)
            ),
            line,
            column,
        )
    })
}

pub(crate) fn inline_wait_seconds(tag: &Tag) -> Option<f64> {
    (tag.name == "wait")
        .then(|| {
            tag.positional_args
                .first()
                .or_else(|| named(tag, "seconds"))
                .and_then(TagValue::number)
        })
        .flatten()
}

/// Programmatic scripts bypass the scanner. Reject invalid value trees before
/// they reach the execution trace, fingerprint or a host projection.
pub(crate) fn validate_bound_arguments(script: &Script) -> Result<()> {
    for tag in &script.tags {
        let (line, column, ..) = tag.source_range;
        let invalid = |message: &str| SyntaxError::new(message, line.max(1), column.max(1));
        for value in tag
            .positional_args
            .iter()
            .chain(tag.named_args.iter().map(|(_, v)| v))
        {
            let TagValue::Parameterized(value) = value else {
                continue;
            };
            if !crate::ast::valid_value_name(&value.name) {
                return Err(invalid("Invalid parameterized value name."));
            }
            if value
                .positional_args
                .iter()
                .chain(value.named_args.iter().map(|(_, v)| v))
                .any(|v| {
                    matches!(v, TagValue::Parameterized(_))
                        || matches!(v, TagValue::Number(n) if !n.is_finite())
                })
            {
                return Err(invalid(
                    "A parameterized value accepts only strings, booleans and finite numbers.",
                ));
            }
            for (index, (key, _)) in value.named_args.iter().enumerate() {
                if !crate::ast::valid_value_name(key)
                    || crate::ast::get_ci(&value.named_args[..index], key).is_some()
                {
                    return Err(invalid("Invalid or repeated name in parameterized value."));
                }
            }
        }
    }
    Ok(())
}

/// Hosts assembling an AST directly bypass the text scanner. Validate its streams
/// before returning them to renderers or adding their pauses to reading estimates.
pub(crate) fn validate_bound_inline_segments(script: &mut Script) -> Result<()> {
    let mut updates = InlineTagUpdates::default();
    for speaker in &mut script.speakers {
        for (_, segments) in &mut speaker.display_name_segments {
            validate_inline_segments(segments, &script.tags, speaker.line_number, &mut updates)?;
        }
    }
    for node in &mut script.steps {
        if let StepKind::Text {
            speaker_segments,
            text_variant_segments,
            ..
        } = &mut node.kind
        {
            validate_inline_segments(
                speaker_segments,
                &script.tags,
                node.line_number,
                &mut updates,
            )?;
            for (_, segments) in text_variant_segments {
                validate_inline_segments(segments, &script.tags, node.line_number, &mut updates)?;
            }
        }
    }
    for item in &mut script.items {
        for (_, segments) in &mut item.label_variant_segments {
            validate_inline_segments(segments, &script.tags, item.line_number, &mut updates)?;
        }
    }
    // Multiple streams may reference the same tag ID. Preserve its original
    // spelling until every stream has checked its corresponding closing tag.
    for (id, canonical, (line, column)) in updates.opening {
        let tag = &mut script.tags[id.0 as usize];
        if tag.name != canonical {
            tag.name = canonical.into();
        }
        if tag.source_range.0 == 0 {
            tag.source_range = (line, column, line, column);
        }
    }
    for (name, canonical) in updates.closing {
        *name = canonical.into();
    }
    Ok(())
}

#[derive(Default)]
struct InlineTagUpdates<'a> {
    opening: Vec<(TagId, &'static str, (u32, u32))>,
    closing: Vec<(&'a mut String, &'static str)>,
}

fn validate_inline_segments<'a>(
    segments: &'a mut [TextSegment],
    tags: &[Tag],
    line: u32,
    updates: &mut InlineTagUpdates<'a>,
) -> Result<()> {
    let mut open = Vec::new();
    for segment in segments {
        match segment {
            TextSegment::Text { .. } => {}
            TextSegment::Tag(id) => {
                let tag = tags
                    .get(id.0 as usize)
                    .ok_or_else(|| error(line, "Invalid inline tag reference."))?;
                let loc = match tag.source_range {
                    (0, ..) => (line, 1),
                    (line, column, ..) => (line, column),
                };
                let (canonical, paired) = inline_tag(&tag.name, loc)?;
                inline_arguments(tag, canonical, loc)?;
                if tag.name != canonical || tag.source_range.0 == 0 {
                    updates.opening.push((*id, canonical, loc));
                }
                if paired {
                    open.push((tag.name.as_str(), loc));
                }
            }
            TextSegment::EndTag { name } => {
                let (canonical, paired) = inline_tag(name, (line, 1))?;
                if !paired {
                    return Err(error(
                        line,
                        format!("Inline tag '<.{name}>' is single-point and cannot be closed."),
                    ));
                }
                let Some((expected, (opening_line, opening_column))) = open.pop() else {
                    return Err(error(
                        line,
                        format!("Inline closing tag '</.{name}>' has no opening tag."),
                    ));
                };
                if !eq_ci(name, expected) {
                    return Err(error(line, format!(
                        "Inline closing tag '</.{name}>' crosses '<.{expected}>' opened at line {opening_line}, column {opening_column}."
                    )));
                }
                if name != canonical {
                    updates.closing.push((name, canonical));
                }
            }
        }
    }
    if let Some((name, (line, column))) = open.pop() {
        return Err(SyntaxError::new(
            format!("Unclosed inline tag '<.{name}>'. Expected '</.{name}>'."),
            line,
            column,
        ));
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PresentationKind {
    Wait,
    Next,
    Duration,
    Skippable,
    Loop,
}

impl PresentationKind {
    // Built-in tag names intentionally use ASCII-only case-insensitive matching
    // (consistent with runtime `eq_ci` lookup and `ast::builtin_tag`), rather than
    // Unicode `lower_invariant` folding (e.g. U+212A Kelvin sign 'K' -> 'k').
    // User text and identifiers remain untouched.
    fn from_name(name: &str) -> Option<Self> {
        if eq_ci(name, "wait") {
            Some(Self::Wait)
        } else if eq_ci(name, "next") {
            Some(Self::Next)
        } else if eq_ci(name, "duration") {
            Some(Self::Duration)
        } else if eq_ci(name, "skippable") {
            Some(Self::Skippable)
        } else if eq_ci(name, "loop") {
            Some(Self::Loop)
        } else {
            None
        }
    }
}

fn presentation(tag: &mut Tag, kind: PresentationKind, line: u32) -> Result<()> {
    match kind {
        PresentationKind::Wait | PresentationKind::Next | PresentationKind::Duration => {
            normalize(tag, line, Some("seconds"), &[])?;
            number(
                tag,
                "seconds",
                line,
                kind == PresentationKind::Duration,
                true,
            )?;
        }
        PresentationKind::Skippable => {
            let count = tag.positional_args.len();
            if count > 2 {
                return Err(tag_error(
                    tag,
                    line,
                    "accepts at most two positional arguments ('enabled', 'seconds')",
                ));
            }
            for (i, name) in ["enabled", "seconds"].iter().enumerate() {
                if count > i && named(tag, name).is_some() {
                    return Err(tag_error(tag, line, format!("repeats argument '{name}'")));
                }
            }
            if count == 1 {
                let seconds = match &tag.positional_args[0] {
                    TagValue::Integer(i) => Some(i.to_string()),
                    TagValue::Number(n) => Some(crate::dotnet::format_f64(*n)),
                    _ => None,
                };
                if let Some(s) = seconds {
                    return Err(tag_error(
                        tag,
                        line,
                        format!(
                            "requires 'enabled' to be a boolean; use .skippable(false, {s}) or .skippable(enabled=false, seconds={s})"
                        ),
                    ));
                }
            }
            for (i, arg) in std::mem::take(&mut tag.positional_args)
                .into_iter()
                .enumerate()
            {
                tag.named_args.push((["enabled", "seconds"][i].into(), arg));
            }
            normalize(tag, line, None, &["enabled", "seconds"])?;
            number(tag, "seconds", line, false, true)?;
            if named(tag, "enabled").is_some_and(|v| !matches!(v, TagValue::Bool(_))) {
                return Err(tag_error(tag, line, "requires 'enabled' to be a boolean"));
            }
        }
        PresentationKind::Loop => {
            normalize(tag, line, Some("count"), &[])?;
            if number(tag, "count", line, false, false)?
                .is_some_and(|n| n < i32::MIN as f64 || n > i32::MAX as f64 || n != n.trunc())
            {
                return Err(tag_error(
                    tag,
                    line,
                    "requires 'count' to be an integer in the supported range",
                ));
            }
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClockKind {
    Declare,
    Select,
    Reset,
}
impl ClockKind {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        if eq_ci(name, "clock") {
            Some(Self::Declare)
        } else if eq_ci(name, "defaultClock") {
            Some(Self::Select)
        } else if eq_ci(name, "resetClock") {
            Some(Self::Reset)
        } else {
            None
        }
    }
}
struct Clock {
    kind: ClockKind,
    name: Option<String>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum TrackKind {
    Create,
    Stop,
    Await,
    AwaitCreated,
}
struct Track {
    kind: TrackKind,
    name: Option<String>,
    source: Option<String>,
}

fn clock_with_kind(tag: &mut Tag, kind: ClockKind, line: u32) -> Result<Clock> {
    if kind == ClockKind::Declare {
        normalize(tag, line, None, &["name", "source"])?;
    } else {
        normalize(tag, line, Some("name"), &[])?;
    }
    let name = string(tag, "name", line, kind == ClockKind::Select, false)?;
    if kind == ClockKind::Declare {
        string(tag, "source", line, false, true)?;
    }
    Ok(Clock { kind, name })
}

fn clock(tag: &mut Tag, line: u32) -> Result<Option<Clock>> {
    let Some(kind) = ClockKind::from_name(&tag.name) else {
        return Ok(None);
    };
    clock_with_kind(tag, kind, line).map(Some)
}

impl TrackKind {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        if eq_ci(name, "track") {
            Some(Self::Create)
        } else if eq_ci(name, "stopTrack") {
            Some(Self::Stop)
        } else if eq_ci(name, "awaitTrack") {
            Some(Self::Await)
        } else if eq_ci(name, "await") {
            Some(Self::AwaitCreated)
        } else {
            None
        }
    }
}

fn track_with_kind(tag: &mut Tag, kind: TrackKind, line: u32) -> Result<Track> {
    if kind == TrackKind::AwaitCreated {
        normalize(tag, line, None, &[])?;
        return Ok(Track {
            kind,
            name: None,
            source: None,
        });
    }
    let source = if kind == TrackKind::Create {
        normalize(tag, line, Some("source"), &["name"])?;
        string(tag, "source", line, true, false)?
    } else {
        normalize(tag, line, Some("name"), &[])?;
        None
    };
    let name = string(tag, "name", line, kind != TrackKind::Create, false)?;
    Ok(Track { kind, name, source })
}

fn track(tag: &mut Tag, line: u32) -> Result<Option<Track>> {
    let Some(kind) = TrackKind::from_name(&tag.name) else {
        return Ok(None);
    };
    track_with_kind(tag, kind, line).map(Some)
}

fn parse_anchor(tag: &mut Tag, line: u32) -> Result<Option<String>> {
    normalize(tag, line, Some("value"), &["clock"])
        .and_then(|()| string(tag, "clock", line, false, false))
        .and_then(|name| number(tag, "value", line, true, false).map(|_| name))
}

#[derive(Default)]
struct ScannedTags {
    clocks: Vec<Clock>,
    tracks: Vec<Track>,
    anchor: Option<Option<String>>,
    errors: [Vec<SyntaxError>; 4],
}

fn locate_tag_error(collecting: bool, tag: &Tag, mut error: SyntaxError) -> SyntaxError {
    let (line, column, ..) = tag.source_range;
    if collecting && line > 0 {
        error.line = line;
        error.column = column;
        error.params.line = Some(line);
    }
    error
}

fn push_tag_error(bucket: &mut Vec<SyntaxError>, collecting: bool, tag: &Tag, error: SyntaxError) {
    bucket.push(locate_tag_error(collecting, tag, error));
}

fn scan_tags(arena: &mut [Tag], tags: &[TagId], line: u32, collecting: bool) -> ScannedTags {
    let mut out = ScannedTags::default();
    for (i, &id) in tags.iter().enumerate() {
        let tag = &mut arena[id.0 as usize];
        if let Some(kind) = PresentationKind::from_name(&tag.name) {
            if let Err(err) = presentation(tag, kind, line) {
                push_tag_error(&mut out.errors[0], collecting, tag, err);
            }
        } else if let Some(kind) = ClockKind::from_name(&tag.name) {
            match clock_with_kind(tag, kind, line) {
                Ok(c) => out.clocks.push(c),
                Err(err) => push_tag_error(&mut out.errors[1], collecting, tag, err),
            }
        } else if let Some(kind) = TrackKind::from_name(&tag.name) {
            match track_with_kind(tag, kind, line) {
                Ok(t) => {
                    if t.kind == TrackKind::AwaitCreated
                        && (i == 0 || !eq_ci(&arena[tags[i - 1].0 as usize].name, "track"))
                    {
                        let tag = &arena[id.0 as usize];
                        let err = tag_error(
                            tag,
                            line,
                            "must immediately follow .track(...) on the same directive",
                        );
                        push_tag_error(&mut out.errors[2], collecting, tag, err);
                    } else {
                        out.tracks.push(t);
                    }
                }
                Err(err) => push_tag_error(&mut out.errors[2], collecting, tag, err),
            }
        } else if eq_ci(&tag.name, "at") {
            if out.anchor.is_some() {
                let err = tag_error(tag, line, "may occur only once on a beat");
                push_tag_error(&mut out.errors[3], collecting, tag, err);
            } else {
                match parse_anchor(tag, line) {
                    Ok(name) => out.anchor = Some(name),
                    Err(err) => push_tag_error(&mut out.errors[3], collecting, tag, err),
                }
            }
        }
    }
    out
}

fn flush_scanned_errors(
    recover: bool,
    mut out: Option<&mut Vec<SyntaxError>>,
    mut scanned_errors: [Vec<SyntaxError>; 4],
    up_to: usize,
) -> Result<()> {
    for bucket in &mut scanned_errors[..up_to] {
        if !recover {
            if !bucket.is_empty() {
                return Err(bucket.swap_remove(0));
            }
        } else if let Some(list) = out.as_deref_mut() {
            list.append(bucket);
        }
    }
    Ok(())
}

// Outer option represents the anchor, inner option is its optional name.
fn anchor<const RECOVER: bool>(
    arena: &mut [Tag],
    tags: &[TagId],
    line: u32,
    errors: &mut ErrorSink<'_, RECOVER>,
) -> Result<Option<Option<String>>> {
    let mut result = None;
    for &id in tags {
        let tag = &mut arena[id.0 as usize];
        if !eq_ci(&tag.name, "at") {
            continue;
        }
        if result.is_some() {
            errors.tag_result::<()>(
                tag,
                Err(tag_error(tag, line, "may occur only once on a beat")),
            )?;
            continue;
        }
        let parsed = parse_anchor(tag, line);
        result = errors.tag_result(tag, parsed)?;
    }
    Ok(result)
}

fn collect<const RECOVER: bool>(
    file: &Script,
    source: &[StepId],
    out: &mut Vec<StepId>,
    choice_scope: Option<(usize, usize)>,
    errors: &mut ErrorSink<'_, RECOVER>,
) -> Result<()> {
    let mut last_choice_end = choice_scope.map(|(start, _)| start);
    for &id in source {
        let node = &file[id];
        out.push(id);
        match &node.kind {
            StepKind::Container {
                items, conditions, ..
            } if choice_scope.is_none() => {
                collect(file, conditions, out, Some((0, items.len())), errors)?;
                for &i in items {
                    let item = &file[i];
                    if let Some(jump) = item.target_jump {
                        out.push(jump);
                    }
                    collect(file, &item.inline_steps, out, None, errors)?;
                }
            }
            StepKind::Conditional { branches } => {
                if branches.is_empty() {
                    errors.report(error(
                        node.line_number,
                        "A conditional requires a #if branch.",
                    ))?;
                }
                for (index, branch) in branches.iter().enumerate() {
                    match branch.expression.as_deref() {
                        Some(expression) if !expression.trim().is_empty() => {}
                        None if (index > 0 || errors.collecting())
                            && index + 1 == branches.len() => {}
                        _ => {
                            errors.report(error(
                                branch.line_number,
                                "Invalid conditional branch expression.",
                            ))?;
                            continue;
                        }
                    }
                    match (branch.choice_range, choice_scope, last_choice_end) {
                        (Some((start, end)), Some((_, limit)), Some(previous))
                            if start >= previous
                                && (start < end || (start == end && errors.collecting()))
                                && end <= limit =>
                        {
                            last_choice_end = Some(end);
                        }
                        // Recovery can discard all children after reporting
                        // their original syntax errors. Keep checking the
                        // surrounding branches without reporting their absence.
                        (None, None, None) if !branch.steps.is_empty() || errors.collecting() => {}
                        _ => {
                            errors.report(error(
                                branch.line_number,
                                "Invalid conditional branch body.",
                            ))?;
                            continue;
                        }
                    }
                    collect(file, &branch.steps, out, branch.choice_range, errors)?;
                }
            }
            _ if choice_scope.is_some() => {
                errors.report(error(
                    node.line_number,
                    "Invalid child of a choice conditional branch.",
                ))?;
            }
            _ => {}
        }
    }
    Ok(())
}
fn add_declaration(
    file: &mut Script,
    index: &mut HashSet<String>,
    id: StepId,
    name: String,
    is_clock: bool,
) -> Result<()> {
    let kind = if is_clock { "clock" } else { "track" };
    let line = file[id].line_number;
    if !index.insert(name.clone()) {
        let declarations = if is_clock {
            &file.clock_declarations
        } else {
            &file.track_declarations
        };
        let previous = declarations
            .iter()
            .find(|(n, _)| n == &name)
            .map(|(_, prev)| *prev)
            .unwrap();
        let first = file[previous].line_number;
        let first = file
            .step_file_path(previous)
            .map_or_else(|| format!("line {first}"), |path| format!("{path}:{first}"));
        return Err(crate::project::bundle_error(
            error(
                line,
                format!(
                    "Named {kind} '{name}' has more than one declaration (first at {first}). Re-enter the same declaration to reuse it, or use a distinct name."
                ),
            ),
            file.step_file_path(id),
        ));
    }
    let declarations = if is_clock {
        &mut file.clock_declarations
    } else {
        &mut file.track_declarations
    };
    declarations.push((name, id));
    Ok(())
}
fn require(declarations: &HashSet<String>, name: &str, line: u32, kind: &str) -> Result<()> {
    if !declarations.contains(name) {
        return Err(error(
            line,
            format!("Named {kind} '{name}' has no declaration in this file."),
        ));
    }
    Ok(())
}
fn validate_defaults_or_item<const RECOVER: bool>(
    arena: &mut [Tag],
    tags: &[TagId],
    line: u32,
    message: &str,
    errors: &mut ErrorSink<'_, RECOVER>,
) -> Result<()> {
    let scanned = scan_tags(arena, tags, line, errors.collecting());
    let mut has_control = !scanned.clocks.is_empty();
    let mut up_to = 2;
    if !has_control || errors.collecting() {
        up_to = 3;
        has_control |= !scanned.tracks.is_empty();
    }
    if !has_control || errors.collecting() {
        up_to = 4;
        has_control |= scanned.anchor.is_some();
    }
    flush_scanned_errors(RECOVER, errors.0.as_deref_mut(), scanned.errors, up_to)?;
    if has_control {
        errors.report(error(line, message))?;
    }
    Ok(())
}

pub(crate) fn validate(file: &mut Script, sections: &SectionIndex) -> Result<()> {
    validate_impl::<false, false>(file, sections, ErrorSink(None), None)
}

pub(crate) fn validate_with_project<const RECOVER: bool>(
    file: &mut Script,
    sections: &SectionIndex,
    errors: Option<&mut Vec<SyntaxError>>,
    project: Option<&ProjectContext>,
) -> Result<()> {
    validate_impl::<true, RECOVER>(file, sections, ErrorSink(errors), project)
}

fn validate_impl<const PROJECT: bool, const RECOVER: bool>(
    file: &mut Script,
    sections: &SectionIndex,
    mut errors: ErrorSink<'_, RECOVER>,
    project: Option<&ProjectContext>,
) -> Result<()> {
    let unlinked = project.is_some_and(|project| project.bundle_defaults().is_some());
    let linked = file.project_layout().is_some();
    file.clock_declarations.clear();
    file.track_declarations.clear();
    let mut clock_declarations = HashSet::new();
    let mut track_declarations = HashSet::new();
    let mut steps = Vec::with_capacity(file.steps.len());
    for block in &file.blocks {
        collect(file, &block.steps, &mut steps, None, &mut errors)?;
    }
    for speaker in &file.speakers {
        validate_defaults_or_item(
            &mut file.tags,
            &speaker.default_tags,
            speaker.line_number,
            "Clock and track controls cannot be speaker defaults.",
            &mut errors,
        )?;
    }
    // References can precede declarations. Defer their checks in source order,
    // so malformed tags and flow targets retain their original precedence.
    let mut references = Vec::new();
    for id in steps {
        let step = &file.steps[id.0 as usize];
        let line = step.line_number;
        for branch in step.conditional_branches() {
            if branch
                .tags
                .iter()
                .any(|&id| crate::ast::builtin_tag(&file.tags[id.0 as usize].name))
            {
                errors.report(error(
                    branch.line_number,
                    "Use built-in timing, clock and track decorators on ordinary anchors inside the conditional branch.",
                ))?;
            }
        }
        if matches!(step.kind, StepKind::Conditional { .. }) && !step.tags.is_empty() {
            errors.report(error(
                line,
                "Place conditional branch decorators on the same line as the branch header.",
            ))?;
        }
        let scanned = scan_tags(&mut file.tags, &step.tags, line, errors.collecting());
        flush_scanned_errors(RECOVER, errors.0.as_deref_mut(), scanned.errors, 4)?;
        let mut cs = scanned.clocks;
        let mut ts = scanned.tracks;
        let mut at = scanned.anchor;
        let ordinary = matches!(&step.kind,StepKind::Directive{name} if !eq_ci(name,"AUTO") && !eq_ci(name,"AUTO_END"));
        if (!cs.is_empty() || at.is_some())
            && !matches!(&step.kind, StepKind::Text { .. })
            && !ordinary
        {
            errors.report(error(
                line,
                "Clock controls and .at are only supported on text and ordinary directive beats.",
            ))?;
            cs.clear();
            at = None;
        }
        if !ts.is_empty() && !ordinary {
            errors.report(error(
                line,
                "Track controls are only supported on ordinary directive beats (#).",
            ))?;
            ts.clear();
        }
        if let Some(Some(name)) = at {
            references.push((id, "clock", name));
        }
        for c in cs {
            if let Some(n) = c.name {
                if c.kind == ClockKind::Declare {
                    errors.result(add_declaration(file, &mut clock_declarations, id, n, true))?;
                } else {
                    references.push((id, "clock", n));
                }
            }
        }
        for t in ts {
            if t.kind == TrackKind::Create {
                let source = t.source.unwrap();
                if !linked
                    && sections.find(&source).is_none()
                    && !(unlinked && crate::project::ProjectTarget::is_external(&source))
                {
                    let error = error(line, format!(
                        "Track source section '{source}' was not found. External file URL loading is not supported in this implementation."
                    ))
                    .with_details(
                        DiagnosticCode::MissingSection,
                        DiagnosticParams {
                            target: Some(source),
                            action: Some(DiagnosticAction::Track),
                            ..Default::default()
                        },
                    );
                    errors.report(error)?;
                }
                if let Some(n) = t.name {
                    errors.result(add_declaration(file, &mut track_declarations, id, n, false))?;
                }
            } else if matches!(t.kind, TrackKind::Stop | TrackKind::Await) {
                references.push((id, "track", t.name.unwrap()));
            }
        }
        if let StepKind::Flow {
            flow_type,
            target_label,
        } = &file[id].kind
        {
            let action = match flow_type {
                FlowType::Jump => Some(DiagnosticAction::Jump),
                FlowType::Call => Some(DiagnosticAction::Call),
                _ => None,
            };
            if let Some(action) = action {
                let verb = action.as_str();
                let target = target_label.as_deref().unwrap_or("");
                if target.trim().is_empty() {
                    errors.report(error(
                        line,
                        format!("Control flow '{verb}' has no target specified."),
                    ))?;
                } else if !(action == DiagnosticAction::Jump
                    && ["return", "break", "end"].iter().any(|x| eq_ci(x, target)))
                    && !linked
                    && sections.find(target).is_none()
                    && !(unlinked && crate::project::ProjectTarget::is_external(target))
                {
                    if let Some(diagnostic) = project
                        .filter(|_| PROJECT)
                        .and_then(|p| p.reference_diagnostic(target, action, line))
                    {
                        // Preview can advance up to the point where it reaches a unique external transfer.
                        if diagnostic.code != DiagnosticCode::ExternalSection || errors.collecting()
                        {
                            errors.report(diagnostic)?;
                        }
                    } else {
                        errors.report(error(
                            line,
                            format!(
                                "Target section '=== {target} ===' not found in file (referenced by {verb} at line {line})."
                            ),
                        )
                        .with_details(
                            DiagnosticCode::MissingSection,
                            DiagnosticParams {
                                target: Some(target.into()),
                                action: Some(action),
                                ..Default::default()
                            },
                        ))?;
                    }
                }
            }
        }
        for &item in file.steps[id.0 as usize].container_items() {
            let item = &file.items[item.0 as usize];
            let line = item.line_number;
            validate_defaults_or_item(
                &mut file.tags,
                &item.tags,
                line,
                "Clock and track controls are not supported on choice items.",
                &mut errors,
            )?;
            if let Some(jump) = item.target_jump.filter(|_| !item.inline_steps.is_empty()) {
                let shorthand = match &file[jump].kind {
                    StepKind::Flow {
                        flow_type,
                        target_label,
                    } => match flow_type {
                        FlowType::Jump => {
                            format!("-> {}", target_label.as_deref().unwrap_or(""))
                        }
                        FlowType::Call => {
                            format!("=> {}", target_label.as_deref().unwrap_or(""))
                        }
                        FlowType::Return => "-> return".into(),
                        FlowType::Break => "-> break".into(),
                        FlowType::End => "-> end".into(),
                    },
                    _ => unreachable!(),
                };
                errors.report(error(
                    line,
                    format!(
                        "Option line jump shorthand '{shorthand}' cannot be combined with an indented branch body at line {line}."
                    ),
                ))?;
            }
        }
    }
    if unlinked {
        return Ok(());
    }
    for (step, kind, name) in references {
        let declarations = if kind == "clock" {
            &clock_declarations
        } else {
            &track_declarations
        };
        errors.result(
            require(declarations, &name, file[step].line_number, kind)
                .map_err(|error| crate::project::bundle_error(error, file.step_file_path(step))),
        )?;
    }
    if file
        .project_layout()
        .is_some_and(|project| !file[project.entry()].is_root)
    {
        return Ok(());
    }
    let result = initial_root(file, &clock_declarations, &track_declarations, &mut errors);
    result.map_err(|error| {
        crate::project::bundle_error(error, file.block_file_path(crate::ast::BlockId(0)))
    })
}

// Without a destination, the recovery pass skips diagnostics already reported
// by the first validation pass. Strict callers always return the first error.
struct ErrorSink<'a, const RECOVER: bool>(Option<&'a mut Vec<SyntaxError>>);

impl<const RECOVER: bool> ErrorSink<'_, RECOVER> {
    fn collecting(&self) -> bool {
        RECOVER && self.0.is_some()
    }

    fn report(&mut self, error: SyntaxError) -> Result<()> {
        if !RECOVER {
            return Err(error);
        }
        if let Some(errors) = self.0.as_deref_mut() {
            errors.push(error);
        }
        Ok(())
    }

    fn result<T>(&mut self, result: Result<T>) -> Result<Option<T>> {
        match result {
            Ok(value) => Ok(Some(value)),
            Err(error) => {
                self.report(error)?;
                Ok(None)
            }
        }
    }

    fn tag_result<T>(&mut self, tag: &Tag, result: Result<T>) -> Result<Option<T>> {
        let collecting = self.collecting();
        self.result(result.map_err(|error| locate_tag_error(collecting, tag, error)))
    }

    fn repeated_checks(&self) -> Self {
        Self(None)
    }
}

fn not_created(kind: &str, name: &str, line: u32) -> SyntaxError {
    error(
        line,
        format!(
            "{kind} '{name}' is referenced before its first creation on this path. Track creation only queues work; use .track(...).await or .awaitTrack(name=...) before depending on its initialization."
        ),
    )
}
fn initial_root<const RECOVER: bool>(
    file: &mut Script,
    clock_declarations: &HashSet<String>,
    track_declarations: &HashSet<String>,
    errors: &mut ErrorSink<'_, RECOVER>,
) -> Result<()> {
    // The first pass already validated each control tag. A malformed control
    // provides no usable state transition for the root-prefix check.
    let mut repeated_checks = errors.repeated_checks();
    let mut created_clocks = HashSet::new();
    let mut created_tracks = HashSet::new();
    let mut possible_default = false;
    let mut other_heads = false;
    let mut queued = false;
    let steps = &file.blocks.iter().find(|b| b.is_root).unwrap().steps;
    for &id in steps {
        if matches!(
            &file[id].kind,
            StepKind::Flow { .. } | StepKind::Container { .. } | StepKind::Conditional { .. }
        ) {
            break;
        }
        let step = &file.steps[id.0 as usize];
        let line = step.line_number;
        let at = anchor(&mut file.tags, &step.tags, line, &mut repeated_checks)?;
        if let Some(name) = &at {
            if name.is_none() && !possible_default {
                errors.report(error(
                    line,
                    ".at requires a current default clock; create an anonymous clock or select .defaultClock(name=...) first.",
                ))?;
            }
            if let Some(n) = name {
                if !other_heads
                    && !created_clocks.contains(n)
                    && (!errors.collecting() || clock_declarations.contains(n))
                {
                    errors.report(not_created("Clock", n, line))?;
                }
            }
            other_heads |= queued;
        }
        let mut control = false;
        let mut non_control = false;
        for &tag in &step.tags {
            let tag = &mut file.tags[tag.0 as usize];
            let c = repeated_checks.result(clock(tag, line))?.flatten();
            let t = if c.is_none() {
                repeated_checks.result(track(tag, line))?.flatten()
            } else {
                None
            };
            if c.is_some() || t.is_some() {
                control = true;
            } else if !eq_ci(&tag.name, "loop") {
                non_control = true;
            }
            if let Some(c) = c {
                if c.kind == ClockKind::Declare {
                    if let Some(n) = c.name {
                        created_clocks.insert(n);
                    } else {
                        possible_default = true;
                    }
                } else {
                    if let Some(n) = c.name {
                        if !other_heads
                            && !created_clocks.contains(&n)
                            && (!errors.collecting() || clock_declarations.contains(&n))
                        {
                            errors.report(not_created("Clock", &n, line))?;
                        }
                    } else if !possible_default {
                        errors
                            .report(error(line, ".resetClock requires a current default clock."))?;
                    }
                    if c.kind == ClockKind::Select {
                        possible_default = true;
                    }
                }
            }
            if let Some(t) = t {
                match t.kind {
                    TrackKind::Create => {
                        if let Some(n) = t.name {
                            created_tracks.insert(n);
                        }
                        queued = true;
                    }
                    TrackKind::Await => {
                        let n = t.name.unwrap();
                        if !created_tracks.contains(&n)
                            && (!errors.collecting() || track_declarations.contains(&n))
                        {
                            errors.report(not_created("Track", &n, line))?;
                        }
                        other_heads |= queued;
                    }
                    TrackKind::AwaitCreated => other_heads |= queued,
                    TrackKind::Stop => {}
                }
            }
        }
        let yields = at.is_some()
            || match &step.kind {
                StepKind::Directive { name } if eq_ci(name, "AUTO") || eq_ci(name, "AUTO_END") => {
                    false
                }
                StepKind::Directive { name } => !name.is_empty() || non_control || !control,
                _ => true,
            };
        if queued && yields {
            other_heads = true;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use crate::{parse, script_errors, DiagnosticCode};

    #[test]
    fn analyzer_retains_independent_validation_failures_and_tag_positions() {
        let source = "#.wait(-1).next(-2)\n#.resetClock\n#.at(1, clock=missing)\n->\n=> Lost\n";
        let errors = script_errors(source);
        let positions: Vec<_> = errors
            .iter()
            .map(|error| (error.line, error.column))
            .collect();
        assert_eq!(positions, [(1, 2), (1, 11), (2, 1), (3, 1), (4, 1), (5, 1)]);
        assert_eq!(errors[5].code, DiagnosticCode::MissingSection);
        assert_eq!(errors[5].params.target.as_deref(), Some("Lost"));
        assert_eq!(
            parse(source).unwrap_err().full_message(),
            ".wait requires 'seconds' to be a finite non-negative number. (Line: 1, Column: 1)"
        );
    }

    #[test]
    fn analyzer_validates_shared_defaults_once_at_the_declaration() {
        let source = "@speaker alex: en=Alex\n  .clock(name=shared)\nalex: First\nalex: Second\n";
        let errors = script_errors(source);
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].line, 1);
    }

    #[test]
    fn analyzer_does_not_repeat_a_recovered_branch_error() {
        let source = "#if ready\n  @primaryLang: ja\n-> Lost\n";
        let errors = script_errors(source);
        let lines: Vec<_> = errors.iter().map(|error| error.line).collect();
        assert_eq!(lines, [2, 3], "{errors:?}");
    }

    #[test]
    fn mixed_invalid_tags_on_step_preserve_category_order_in_strict_and_recovery_modes() {
        let source = "#.at(bad).track(123).clock(foo=1).wait(-1)\n";
        assert_eq!(
            parse(source).unwrap_err().message,
            ".wait requires 'seconds' to be a finite non-negative number."
        );
        assert_eq!(
            parse("#.at(bad).track(123).clock(foo=1)\n")
                .unwrap_err()
                .message,
            ".clock does not accept argument 'foo'."
        );
        assert_eq!(
            parse("#.at(bad).track(123)\n").unwrap_err().message,
            ".track requires 'source' to be a non-empty string."
        );

        let errors = script_errors(source);
        let messages: Vec<_> = errors.iter().map(|e| e.message.as_str()).collect();
        assert_eq!(
            messages,
            [
                ".at requires 'value' to be a finite number.",
                ".track requires 'source' to be a non-empty string.",
                ".clock does not accept argument 'foo'.",
                ".wait requires 'seconds' to be a finite non-negative number.",
            ]
        );
        let columns: Vec<_> = errors.iter().map(|e| (e.line, e.column)).collect();
        assert_eq!(columns, [(1, 2), (1, 10), (1, 21), (1, 34)]);
    }

    #[test]
    fn mixed_invalid_tags_on_speaker_default_preserve_strict_short_circuit_and_recovery_order() {
        let clock_then_bad_track = "@speaker alex: en=Alex\n  .clock(name=shared).track(123)\n";
        assert_eq!(
            parse(clock_then_bad_track).unwrap_err().message,
            "Clock and track controls cannot be speaker defaults."
        );
        let errors = script_errors(clock_then_bad_track);
        let messages: Vec<_> = errors.iter().map(|e| e.message.as_str()).collect();
        assert_eq!(
            messages,
            [
                "Clock and track controls cannot be speaker defaults.",
                ".track requires 'source' to be a non-empty string.",
            ]
        );

        let clock_then_bad_wait = "@speaker alex: en=Alex\n  .clock(name=shared).wait(-1)\n";
        assert_eq!(
            parse(clock_then_bad_wait).unwrap_err().message,
            ".wait requires 'seconds' to be a finite non-negative number."
        );
        let errors = script_errors(clock_then_bad_wait);
        let messages: Vec<_> = errors.iter().map(|e| e.message.as_str()).collect();
        assert_eq!(
            messages,
            [
                "Clock and track controls cannot be speaker defaults.",
                ".wait requires 'seconds' to be a finite non-negative number.",
            ]
        );

        let track_then_bad_anchor =
            "@speaker alex: en=Alex\n  .track(S).at(bad)\n=== S ===\n: ok\n";
        assert_eq!(
            parse(track_then_bad_anchor).unwrap_err().message,
            "Clock and track controls cannot be speaker defaults."
        );
        let errors = script_errors(track_then_bad_anchor);
        let messages: Vec<_> = errors.iter().map(|e| e.message.as_str()).collect();
        assert_eq!(
            messages,
            [
                "Clock and track controls cannot be speaker defaults.",
                ".at requires 'value' to be a finite number.",
            ]
        );
    }

    #[test]
    fn mixed_invalid_tags_on_choice_item_preserve_order() {
        let source = "#choice\n  * [Option].clock(name=shared).track(123)\n    : ok\n";
        assert_eq!(
            parse(source).unwrap_err().message,
            "Clock and track controls are not supported on choice items."
        );
        let errors = script_errors(source);
        let messages: Vec<_> = errors.iter().map(|e| e.message.as_str()).collect();
        assert_eq!(
            messages,
            [
                "Clock and track controls are not supported on choice items.",
                ".track requires 'source' to be a non-empty string.",
            ]
        );
    }

    #[test]
    fn await_adjacency_self_referential_at_and_declaration_order_stay_intact() {
        let bad_await = "#.track(S).wait(1).await\n=== S ===\n: ok\n";
        assert_eq!(
            parse(bad_await).unwrap_err().message,
            ".await must immediately follow .track(...) on the same directive."
        );

        let self_ref = "#.at(1, clock=c).clock(name=c)\n";
        assert!(
            parse(self_ref)
                .unwrap_err()
                .message
                .starts_with("Clock 'c' is referenced before its first creation on this path."),
            "unexpected error for self-referential .at/.clock"
        );

        let ordered = "#.clock(name=b)\n#.clock(name=a)\n#.track(S, name=t2)\n#.track(S, name=t1)\n=== S ===\n: ok\n";
        let script = parse(ordered).expect("valid script");
        let clock_names: Vec<_> = script
            .clock_declarations
            .iter()
            .map(|(n, _)| n.as_str())
            .collect();
        let track_names: Vec<_> = script
            .track_declarations
            .iter()
            .map(|(n, _)| n.as_str())
            .collect();
        assert_eq!(clock_names, ["b", "a"]);
        assert_eq!(track_names, ["t2", "t1"]);
    }

    #[test]
    fn flush_scanned_errors_preserves_category_order_source_order_and_strict_short_circuit() {
        use super::{flush_scanned_errors, SyntaxError};

        let make_buckets = || {
            [
                vec![
                    SyntaxError::new("pres-1", 1, 10),
                    SyntaxError::new("pres-2", 1, 50),
                ],
                vec![
                    SyntaxError::new("clock-1", 1, 20),
                    SyntaxError::new("clock-2", 1, 60),
                ],
                vec![
                    SyntaxError::new("track-1", 1, 30),
                    SyntaxError::new("track-2", 1, 70),
                ],
                vec![
                    SyntaxError::new("anchor-1", 1, 40),
                    SyntaxError::new("anchor-2", 1, 80),
                ],
            ]
        };

        // Recovery mode emits buckets 0..up_to in category order and source order within each category.
        let mut collected = Vec::new();
        flush_scanned_errors(true, Some(&mut collected), make_buckets(), 4).unwrap();
        let messages: Vec<_> = collected.iter().map(|e| e.message.as_str()).collect();
        assert_eq!(
            messages,
            [
                "pres-1", "pres-2", "clock-1", "clock-2", "track-1", "track-2", "anchor-1",
                "anchor-2",
            ]
        );

        // Strict mode short-circuits at the first error in the lowest non-empty category < up_to.
        assert_eq!(
            flush_scanned_errors(false, None, make_buckets(), 4)
                .unwrap_err()
                .message,
            "pres-1"
        );
        let mut no_pres = make_buckets();
        no_pres[0].clear();
        assert_eq!(
            flush_scanned_errors(false, None, no_pres, 4)
                .unwrap_err()
                .message,
            "clock-1"
        );
        let mut only_track_and_anchor = make_buckets();
        only_track_and_anchor[0].clear();
        only_track_and_anchor[1].clear();
        assert!(flush_scanned_errors(false, None, only_track_and_anchor, 2).is_ok());

        // End-to-end strict mode with interleaved duplicate-category malformed tags picks
        // the first error in the lowest category.
        let interleaved =
            "#.at(a).track(1).clock(x=1).wait(-1).at(b).track(2).clock(y=2).next(-2)\n";
        assert_eq!(
            parse(interleaved).unwrap_err().message,
            ".wait requires 'seconds' to be a finite non-negative number."
        );
        let no_pres_interleaved = "#.at(a).track(1).clock(x=1).at(b).track(2).clock(y=2)\n";
        assert_eq!(
            parse(no_pres_interleaved).unwrap_err().message,
            ".clock does not accept argument 'x'."
        );
    }

    #[test]
    fn builtin_tag_matching_is_ascii_only_and_matches_runtime_lookup() {
        let ascii = "#.sKippable(abc)\n";
        let kelvin = "#.s\u{212a}ippable(abc)\n";

        assert_eq!(
            parse(ascii).unwrap_err().message,
            ".sKippable requires 'enabled' to be a boolean."
        );
        assert_eq!(script_errors(ascii).len(), 1);

        // U+212A (Kelvin sign 'K') must NOT match the built-in ASCII 'skippable' tag.
        assert!(
            parse(kelvin).is_ok(),
            "non-ASCII Kelvin sign should be a custom tag"
        );
        assert!(script_errors(kelvin).is_empty());

        assert!(crate::ast::builtin_tag("sKippable"));
        assert!(!crate::ast::builtin_tag("s\u{212a}ippable"));

        // Runtime presentation lookup must agree with validator matching.
        let mut ascii_session =
            crate::runtime::PreparedScript::parse(": Hello\n  .sKippable(false)\n")
                .unwrap()
                .into_sequencer(1);
        ascii_session.start(None, None, None).unwrap();
        let mut ascii_pres = crate::runtime::PresentationController::new(None);
        ascii_pres
            .setup_for_current_beat(&mut ascii_session)
            .unwrap();
        assert!(!ascii_pres.can_fast_forward());

        let mut kelvin_session =
            crate::runtime::PreparedScript::parse(": Hello\n  .s\u{212a}ippable(false)\n")
                .unwrap()
                .into_sequencer(1);
        kelvin_session.start(None, None, None).unwrap();
        let mut kelvin_pres = crate::runtime::PresentationController::new(None);
        kelvin_pres
            .setup_for_current_beat(&mut kelvin_session)
            .unwrap();
        assert!(kelvin_pres.can_fast_forward());
    }
}
