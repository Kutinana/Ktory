use crate::ast::{
    eq_ci, FlowType, Script, SectionIndex, StepId, StepKind, SyntaxError, Tag, TagId, TagValue,
};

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
            ))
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

fn presentation(tag: &mut Tag, line: u32) -> Result<()> {
    match crate::dotnet::lower_invariant(&tag.name).as_str() {
        "wait" | "next" | "duration" => {
            normalize(tag, line, Some("seconds"), &[])?;
            number(tag, "seconds", line, eq_ci(&tag.name, "duration"), true)?;
        }
        "skippable" => {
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
                    return Err(tag_error(tag,line,format!("requires 'enabled' to be a boolean; use .skippable(false, {s}) or .skippable(enabled=false, seconds={s})")));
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
        "loop" => {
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
        _ => {}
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
        [
            ("clock", Self::Declare),
            ("defaultClock", Self::Select),
            ("resetClock", Self::Reset),
        ]
        .into_iter()
        .find_map(|(candidate, kind)| eq_ci(candidate, name).then_some(kind))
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

fn clock(tag: &mut Tag, line: u32) -> Result<Option<Clock>> {
    let Some(kind) = ClockKind::from_name(&tag.name) else {
        return Ok(None);
    };
    if kind == ClockKind::Declare {
        normalize(tag, line, None, &["name", "source"])?;
    } else {
        normalize(tag, line, Some("name"), &[])?;
    }
    let name = string(tag, "name", line, kind == ClockKind::Select, false)?;
    if kind == ClockKind::Declare {
        string(tag, "source", line, false, true)?;
    }
    Ok(Some(Clock { kind, name }))
}

impl TrackKind {
    pub(crate) fn from_name(name: &str) -> Option<Self> {
        [
            ("track", Self::Create),
            ("stopTrack", Self::Stop),
            ("awaitTrack", Self::Await),
            ("await", Self::AwaitCreated),
        ]
        .into_iter()
        .find_map(|(candidate, kind)| eq_ci(candidate, name).then_some(kind))
    }
}

fn track(tag: &mut Tag, line: u32) -> Result<Option<Track>> {
    let Some(kind) = TrackKind::from_name(&tag.name) else {
        return Ok(None);
    };
    if kind == TrackKind::AwaitCreated {
        normalize(tag, line, None, &[])?;
        return Ok(Some(Track {
            kind,
            name: None,
            source: None,
        }));
    }
    let source = if kind == TrackKind::Create {
        normalize(tag, line, Some("source"), &["name"])?;
        string(tag, "source", line, true, false)?
    } else {
        normalize(tag, line, Some("name"), &[])?;
        None
    };
    let name = string(tag, "name", line, kind != TrackKind::Create, false)?;
    Ok(Some(Track { kind, name, source }))
}

fn clocks(arena: &mut [Tag], tags: &[TagId], line: u32) -> Result<Vec<Clock>> {
    let mut result = Vec::new();
    for &id in tags {
        if let Some(c) = clock(&mut arena[id.0 as usize], line)? {
            result.push(c);
        }
    }
    Ok(result)
}
fn tracks(arena: &mut [Tag], tags: &[TagId], line: u32) -> Result<Vec<Track>> {
    let mut result = Vec::new();
    for (i, &id) in tags.iter().enumerate() {
        if let Some(t) = track(&mut arena[id.0 as usize], line)? {
            if t.kind == TrackKind::AwaitCreated
                && (i == 0 || !eq_ci(&arena[tags[i - 1].0 as usize].name, "track"))
            {
                return Err(tag_error(
                    &arena[id.0 as usize],
                    line,
                    "must immediately follow .track(...) on the same directive",
                ));
            }
            result.push(t);
        }
    }
    Ok(result)
}
// Outer option represents the anchor, inner option is its optional name.
fn anchor(arena: &mut [Tag], tags: &[TagId], line: u32) -> Result<Option<Option<String>>> {
    let mut result = None;
    for &id in tags {
        let tag = &mut arena[id.0 as usize];
        if !eq_ci(&tag.name, "at") {
            continue;
        }
        if result.is_some() {
            return Err(tag_error(tag, line, "may occur only once on a beat"));
        }
        normalize(tag, line, Some("value"), &["clock"])?;
        let name = string(tag, "clock", line, false, false)?;
        number(tag, "value", line, true, false)?;
        result = Some(name);
    }
    Ok(result)
}

fn collect(file: &Script, source: &[StepId], out: &mut Vec<StepId>) {
    for &id in source {
        out.push(id);
        if let StepKind::Container { items, .. } = &file[id].kind {
            for &i in items {
                let item = &file[i];
                if let Some(jump) = item.target_jump {
                    out.push(jump);
                }
                collect(file, &item.inline_steps, out);
            }
        }
    }
}
fn add_declaration(file: &mut Script, id: StepId, name: String, is_clock: bool) -> Result<()> {
    let kind = if is_clock { "clock" } else { "track" };
    let line = file[id].line_number;
    let declarations = if is_clock {
        &file.clock_declarations
    } else {
        &file.track_declarations
    };
    if let Some((_, previous)) = declarations.iter().find(|(n, _)| n == &name) {
        return Err(error(line,format!("Named {kind} '{name}' has more than one declaration (first at line {}). Re-enter the same declaration to reuse it, or use a distinct name.",file[*previous].line_number)));
    }
    let declarations = if is_clock {
        &mut file.clock_declarations
    } else {
        &mut file.track_declarations
    };
    declarations.push((name, id));
    Ok(())
}
fn require(declarations: &[(String, StepId)], name: &str, line: u32, kind: &str) -> Result<()> {
    if !declarations.iter().any(|(n, _)| n == name) {
        return Err(error(
            line,
            format!("Named {kind} '{name}' has no declaration in this file."),
        ));
    }
    Ok(())
}
fn validate_defaults_or_item(
    arena: &mut [Tag],
    tags: &[TagId],
    line: u32,
    message: &str,
) -> Result<()> {
    for &id in tags {
        presentation(&mut arena[id.0 as usize], line)?;
    }
    if !clocks(arena, tags, line)?.is_empty()
        || !tracks(arena, tags, line)?.is_empty()
        || anchor(arena, tags, line)?.is_some()
    {
        return Err(error(line, message));
    }
    Ok(())
}

pub(crate) fn validate(file: &mut Script, sections: &SectionIndex) -> Result<()> {
    file.clock_declarations.clear();
    file.track_declarations.clear();
    let mut steps = Vec::with_capacity(file.steps.len());
    for block in &file.blocks {
        collect(file, &block.steps, &mut steps);
    }
    for speaker in &file.speakers {
        validate_defaults_or_item(
            &mut file.tags,
            &speaker.default_tags,
            speaker.line_number,
            "Clock and track controls cannot be speaker defaults.",
        )?;
    }
    // References can precede declarations. Defer their checks in source order,
    // so malformed tags and flow targets retain their original precedence.
    let mut references = Vec::new();
    for id in steps {
        let step = &file.steps[id.0 as usize];
        let line = step.line_number;
        for &tag in &step.tags {
            presentation(&mut file.tags[tag.0 as usize], line)?;
        }
        let cs = clocks(&mut file.tags, &step.tags, line)?;
        let ts = tracks(&mut file.tags, &step.tags, line)?;
        let at = anchor(&mut file.tags, &step.tags, line)?;
        let ordinary = matches!(&step.kind,StepKind::Directive{name} if !eq_ci(name,"AUTO") && !eq_ci(name,"AUTO_END"));
        if (!cs.is_empty() || at.is_some())
            && !matches!(&step.kind, StepKind::Text { .. })
            && !ordinary
        {
            return Err(error(
                line,
                "Clock controls and .at are only supported on text and ordinary directive beats.",
            ));
        }
        if !ts.is_empty() && !ordinary {
            return Err(error(
                line,
                "Track controls are only supported on ordinary directive beats (#).",
            ));
        }
        if let Some(Some(name)) = at {
            references.push((line, "clock", name));
        }
        for c in cs {
            if let Some(n) = c.name {
                if c.kind == ClockKind::Declare {
                    add_declaration(file, id, n, true)?;
                } else {
                    references.push((line, "clock", n));
                }
            }
        }
        for t in ts {
            if t.kind == TrackKind::Create {
                let source = t.source.unwrap();
                if sections.find(&source).is_none() {
                    return Err(error(line,format!("Track source section '{source}' was not found. External file URL loading is not supported in this implementation.")));
                }
                if let Some(n) = t.name {
                    add_declaration(file, id, n, false)?;
                }
            } else if matches!(t.kind, TrackKind::Stop | TrackKind::Await) {
                references.push((line, "track", t.name.unwrap()));
            }
        }
        if let StepKind::Flow {
            flow_type,
            target_label,
        } = &file[id].kind
        {
            let verb = match flow_type {
                FlowType::Jump => "jump",
                FlowType::Call => "call",
                _ => "",
            };
            if !verb.is_empty() {
                let target = target_label.as_deref().unwrap_or("");
                if target.trim().is_empty() {
                    return Err(error(
                        line,
                        format!("Control flow '{verb}' has no target specified."),
                    ));
                }
                if !(verb == "jump" && ["return", "break", "end"].iter().any(|x| eq_ci(x, target)))
                    && sections.find(target).is_none()
                {
                    return Err(error(line,format!("Target section '=== {target} ===' not found in file (referenced by {verb} at line {line}).")));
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
                return Err(error(line,format!("Option line jump shorthand '{shorthand}' cannot be combined with an indented branch body at line {line}.")));
            }
        }
    }
    for (line, kind, name) in references {
        let declarations = if kind == "clock" {
            &file.clock_declarations
        } else {
            &file.track_declarations
        };
        require(declarations, &name, line, kind)?;
    }
    initial_root(file)
}

fn not_created(kind: &str, name: &str, line: u32) -> SyntaxError {
    error(line,format!("{kind} '{name}' is referenced before its first creation on this path. Track creation only queues work; use .track(...).await or .awaitTrack(name=...) before depending on its initialization."))
}
fn initial_root(file: &mut Script) -> Result<()> {
    let mut created_clocks = Vec::new();
    let mut created_tracks = Vec::new();
    let mut possible_default = false;
    let mut other_heads = false;
    let mut queued = false;
    let steps = &file.blocks.iter().find(|b| b.is_root).unwrap().steps;
    for &id in steps {
        if matches!(
            &file[id].kind,
            StepKind::Flow { .. } | StepKind::Container { .. }
        ) {
            break;
        }
        let step = &file.steps[id.0 as usize];
        let line = step.line_number;
        let at = anchor(&mut file.tags, &step.tags, line)?;
        if let Some(name) = &at {
            if name.is_none() && !possible_default {
                return Err(error(line,".at requires a current default clock; create an anonymous clock or select .defaultClock(name=...) first."));
            }
            if let Some(n) = name {
                if !other_heads && !created_clocks.contains(n) {
                    return Err(not_created("Clock", n, line));
                }
            }
            other_heads |= queued;
        }
        let mut control = false;
        let mut non_control = false;
        for &tag in &step.tags {
            let tag = &mut file.tags[tag.0 as usize];
            let c = clock(tag, line)?;
            let t = track(tag, line)?;
            if c.is_some() || t.is_some() {
                control = true;
            } else if !eq_ci(&tag.name, "loop") {
                non_control = true;
            }
            if let Some(c) = c {
                if c.kind == ClockKind::Declare {
                    if let Some(n) = c.name {
                        created_clocks.push(n);
                    } else {
                        possible_default = true;
                    }
                } else {
                    if let Some(n) = c.name {
                        if !other_heads && !created_clocks.contains(&n) {
                            return Err(not_created("Clock", &n, line));
                        }
                    } else if !possible_default {
                        return Err(error(line, ".resetClock requires a current default clock."));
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
                            created_tracks.push(n);
                        }
                        queued = true;
                    }
                    TrackKind::Await => {
                        let n = t.name.unwrap();
                        if !created_tracks.contains(&n) {
                            return Err(not_created("Track", &n, line));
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
