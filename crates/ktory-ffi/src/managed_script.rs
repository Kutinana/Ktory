//! Import the public managed AST for standalone KtorySequencer(KtoryFile) callers.
//! All arena references are allocated here; input can only express a tree.
use ktory_bridge::{array, optional};
use ktory_core::{ast::*, json::Json};

type Result<T> = std::result::Result<T, String>;
fn field<'a>(j: &'a Json, key: &str) -> Result<&'a Json> {
    j.get(key).ok_or_else(|| format!("Missing AST field {key}"))
}
fn text(j: &Json) -> Result<String> {
    j.as_str()
        .map(str::to_owned)
        .ok_or_else(|| "Expected AST string".into())
}
fn string(j: &Json, k: &str) -> Result<String> {
    text(field(j, k)?)
}
fn opt_string(j: &Json, k: &str) -> Result<Option<String>> {
    match field(j, k)? {
        Json::Null => Ok(None),
        v => text(v).map(Some),
    }
}
fn num(j: &Json, k: &str) -> Result<u32> {
    match field(j, k)? {
        Json::Number(v) => v.parse().map_err(|_| format!("Invalid {k}")),
        _ => Err(format!("Expected integer {k}")),
    }
}
fn flag(j: &Json, k: &str) -> Result<bool> {
    match field(j, k)? {
        Json::Bool(v) => Ok(*v),
        _ => Err(format!("Expected boolean {k}")),
    }
}
fn list(j: &Json) -> Result<&[Json]> {
    j.as_array().ok_or_else(|| "Expected AST list".into())
}
fn map<T>(j: &Json, mut read: impl FnMut(&Json) -> Result<T>) -> Result<Vec<(String, T)>> {
    let Json::Object(fields) = j else {
        return Err("Expected AST map".into());
    };
    fields
        .iter()
        .map(|(key, value)| Ok((key.clone(), read(value)?)))
        .collect()
}
fn variants(j: &Json, k: &str) -> Result<Vec<(String, String)>> {
    map(field(j, k)?, text)
}
fn segments(s: &mut Script, j: Option<&Json>) -> Result<Vec<TextSegment>> {
    let Some(j) = j.filter(|j| !matches!(j, Json::Null)) else {
        return Ok(Vec::new());
    };
    list(j)?
        .iter()
        .map(|segment| {
            let kind = segment.get("kind").map(text).transpose()?;
            match kind.as_deref().unwrap_or("text") {
                "text" => Ok(TextSegment::Text {
                    content: string(segment, "content")?,
                    is_literal: flag(
                        segment,
                        if segment.get("isLiteral").is_some() {
                            "isLiteral"
                        } else {
                            "literal"
                        },
                    )?,
                }),
                "tag" => Ok(TextSegment::Tag(tag(
                    s,
                    segment,
                    "positionalArgs",
                    "namedArgs",
                )?)),
                "endTag" => Ok(TextSegment::EndTag {
                    name: string(segment, "name")?,
                }),
                _ => Err("Unknown text segment kind".into()),
            }
        })
        .collect()
}
fn segment_variants(s: &mut Script, j: &Json) -> Result<Vec<(String, Vec<TextSegment>)>> {
    match j.get("segments") {
        Some(entries) => map(entries, |v| segments(s, Some(v))),
        None => Ok(Vec::new()),
    }
}
fn argument(j: &Json) -> Result<TagValue> {
    if j.get("name").is_some() {
        return Ok(TagValue::Parameterized(Box::new(ParameterizedValue {
            name: string(j, "name")?,
            positional_args: list(field(j, "positionalArgs")?)?
                .iter()
                .map(scalar_argument)
                .collect::<Result<_>>()?,
            named_args: map(field(j, "namedArgs")?, scalar_argument)?,
        })));
    }
    scalar_argument(j)
}

// Managed callers can edit a parsed AST. Never recurse through arbitrary objects.
fn scalar_argument(j: &Json) -> Result<TagValue> {
    match j {
        Json::Bool(v) => Ok(TagValue::Bool(*v)),
        Json::String(v) => Ok(TagValue::String(v.clone())),
        Json::Number(v) => v
            .parse()
            .map(TagValue::Integer)
            .or_else(|_| v.parse().map(TagValue::Number))
            .map_err(|_| "Invalid tag number".into()),
        Json::Object(fields) if fields.len() == 1 => match j.get("number").and_then(Json::as_str) {
            Some("Infinity") => Ok(TagValue::Number(f64::INFINITY)),
            Some("-Infinity") => Ok(TagValue::Number(f64::NEG_INFINITY)),
            Some("NaN") => Ok(TagValue::Number(f64::NAN)),
            _ => Err("Invalid tag argument".into()),
        },
        _ => Err("Invalid tag argument".into()),
    }
}
fn tag(s: &mut Script, j: &Json, positional: &str, named: &str) -> Result<TagId> {
    let id = TagId(s.tags.len() as u32);
    let source_range = match j.get("sourceRange") {
        Some(range) => (
            num(range, "line")?,
            num(range, "column")?,
            num(range, "endLine")?,
            num(range, "endColumn")?,
        ),
        None => (0, 0, 0, 0),
    };
    let duplicate_named_args = match j.get("duplicateNamedArgs") {
        Some(args) => list(args)?.iter().map(text).collect::<Result<_>>()?,
        None => Vec::new(),
    };
    s.tags.push(Tag {
        name: string(j, "name")?,
        positional_args: list(field(j, positional)?)?
            .iter()
            .map(argument)
            .collect::<Result<_>>()?,
        named_args: map(field(j, named)?, argument)?,
        source_range,
        duplicate_named_args,
    });
    Ok(id)
}
fn tags(s: &mut Script, j: &Json) -> Result<Vec<TagId>> {
    list(field(j, "tags")?)?
        .iter()
        .map(|v| tag(s, v, "pos", "named"))
        .collect()
}
fn steps(s: &mut Script, j: &Json, block: BlockId) -> Result<Vec<StepId>> {
    list(field(j, "steps")?)?
        .iter()
        .map(|v| step(s, v, block))
        .collect()
}
fn branch(s: &mut Script, j: &Json, block: BlockId) -> Result<ConditionalBranch> {
    let choice_range = match field(j, "choiceRange")? {
        Json::Null => None,
        value => {
            let [Json::Number(start), Json::Number(end)] = list(value)? else {
                return Err("Expected two choice range indices".into());
            };
            Some((
                start.parse().map_err(|_| "Invalid choice range start")?,
                end.parse().map_err(|_| "Invalid choice range end")?,
            ))
        }
    };
    Ok(ConditionalBranch {
        expression: opt_string(j, "expression")?,
        line_number: num(j, "lineNumber")?,
        column_number: num(j, "columnNumber")?,
        tags: tags(s, j)?,
        steps: steps(s, j, block)?,
        choice_range,
    })
}

fn ensure_no_legacy_guard(j: &Json) -> Result<()> {
    if j.get("guard")
        .is_some_and(|guard| !matches!(guard, Json::Null))
    {
        return Err("Use conditional blocks in the editable AST instead of legacy guards.".into());
    }
    Ok(())
}

fn step(s: &mut Script, j: &Json, block: BlockId) -> Result<StepId> {
    ensure_no_legacy_guard(j)?;
    let kind = match string(j, "kind")?.as_str() {
        "text" => StepKind::Text {
            speaker: opt_string(j, "speaker")?,
            speaker_segments: segments(s, j.get("speakerSegments"))?,
            text_variants: variants(j, "variants")?,
            text_variant_segments: segment_variants(s, j)?,
            section: Some(block),
        },
        "directive" => StepKind::Directive {
            name: string(j, "name")?,
        },
        "flow" => StepKind::Flow {
            flow_type: match string(j, "flow")?.as_str() {
                "Jump" => FlowType::Jump,
                "Call" => FlowType::Call,
                "Return" => FlowType::Return,
                "Break" => FlowType::Break,
                "End" => FlowType::End,
                _ => return Err("Invalid flow type".into()),
            },
            target_label: opt_string(j, "target")?,
        },
        "container" => StepKind::Container {
            name: string(j, "name")?,
            items: list(field(j, "items")?)?
                .iter()
                .map(|v| item(s, v, block))
                .collect::<Result<_>>()?,
            conditions: match j.get("conditions") {
                Some(conditions) => list(conditions)?
                    .iter()
                    .map(|condition| step(s, condition, block))
                    .collect::<Result<_>>()?,
                None => Vec::new(),
            },
        },
        "conditional" => StepKind::Conditional {
            branches: list(field(j, "branches")?)?
                .iter()
                .map(|value| branch(s, value, block))
                .collect::<Result<_>>()?,
        },
        _ => return Err("Unknown node kind".into()),
    };
    let tags = tags(s, j)?;
    let id = StepId(s.steps.len() as u32);
    s.steps.push(Step {
        kind,
        tags,
        line_number: num(j, "line")?,
        source_column: num(j, "column")?,
        lexical_auto_policy: None,
    });
    Ok(id)
}
fn item(s: &mut Script, j: &Json, block: BlockId) -> Result<ItemId> {
    ensure_no_legacy_guard(j)?;
    let inline_steps = steps(s, j, block)?;
    let target_jump = match field(j, "target")? {
        Json::Null => None,
        t => Some(step(s, t, block)?),
    };
    let tags = tags(s, j)?;
    let label_variant_segments = segment_variants(s, j)?;
    let id = ItemId(s.items.len() as u32);
    s.items.push(ContainerItem {
        id: string(j, "id")?,
        marker: match string(j, "marker")?.as_str() {
            "*" => '*',
            "+" => '+',
            _ => return Err("Invalid option marker".into()),
        },
        line_number: num(j, "line")?,
        section: Some(block),
        tags,
        label_variants: variants(j, "variants")?,
        label_variant_segments,
        inline_steps,
        target_jump,
    });
    Ok(id)
}

pub fn decode(j: &Json) -> Result<Script> {
    let mut s = Script {
        source_fingerprint: opt_string(j, "fingerprint")?,
        default_lang: opt_string(j, "defaultLang")?,
        has_explicit_default_lang: flag(j, "explicitDefault")?,
        has_localization: flag(j, "localized")?,
        tag_check_disabled: flag(j, "tagCheckDisabled")?,
        metadata: variants(j, "metadata")?,
        blocks: vec![],
        ..Script::default()
    };
    for v in list(field(j, "speakers")?)? {
        let aliases: Vec<_> = list(field(v, "aliases")?)?
            .iter()
            .map(text)
            .collect::<Result<_>>()?;
        let sid = SpeakerId(s.speakers.len() as u32);
        s.speakers_by_alias
            .extend(aliases.iter().map(|a| (a.clone(), sid)));
        let default_tags = tags(&mut s, v)?;
        let display_name_segments = segment_variants(&mut s, v)?;
        s.speakers.push(Speaker {
            id: opt_string(v, "id")?,
            line_number: num(v, "line")?,
            aliases,
            display_names: variants(v, "names")?,
            display_name_segments,
            default_tags,
        });
    }
    let blocks = list(field(j, "blocks")?)?;
    if blocks.is_empty() || !flag(&blocks[0], "isRoot")? {
        return Err("Missing root section".into());
    }
    let header = SectionLanguages {
        default_language: opt_string(&blocks[0], "default")?,
        primary_language: opt_string(&blocks[0], "primary")?,
        secondary_language: opt_string(&blocks[0], "secondary")?,
    };
    for v in blocks {
        let block = BlockId(s.blocks.len() as u32);
        let steps = steps(&mut s, v, block)?;
        let declared_languages = SectionLanguages {
            default_language: opt_string(v, "default")?,
            primary_language: opt_string(v, "primary")?,
            secondary_language: opt_string(v, "secondary")?,
        };
        let languages = SectionLanguages {
            default_language: declared_languages
                .default_language
                .clone()
                .or_else(|| s.default_lang.clone()),
            primary_language: declared_languages
                .primary_language
                .clone()
                .or_else(|| header.primary_language.clone()),
            secondary_language: declared_languages
                .secondary_language
                .clone()
                .or_else(|| header.secondary_language.clone()),
        };
        s.blocks.push(Block {
            label: string(v, "label")?,
            is_root: flag(v, "isRoot")?,
            start_line_number: num(v, "start")?,
            end_line_number: num(v, "end")?,
            steps,
            declared_languages,
            languages,
        });
    }
    s.validate_bound_script().map_err(|e| e.full_message())?;
    Ok(s)
}

fn fields<T>(values: &[(String, T)], project: impl Fn(&T) -> Json) -> Json {
    Json::Object(
        values
            .iter()
            .map(|(name, value)| (name.clone(), project(value)))
            .collect(),
    )
}

fn strings(values: &[(String, String)]) -> Json {
    fields(values, |value| value.as_str().into())
}

fn argument_json(argument: &TagValue) -> Json {
    match argument {
        TagValue::Parameterized(value) => Json::object([
            ("name", value.name.as_str().into()),
            (
                "positionalArgs",
                array(&value.positional_args, argument_json),
            ),
            ("namedArgs", fields(&value.named_args, argument_json)),
        ]),
        TagValue::Bool(value) => (*value).into(),
        TagValue::String(value) => value.as_str().into(),
        TagValue::Integer(value) => (*value).into(),
        TagValue::Number(value) if value.is_finite() => {
            let mut number = ktory_core::dotnet::format_f64(*value);
            if !number.contains(['.', 'E', 'e']) {
                number.push_str(".0");
            }
            Json::Number(number)
        }
        TagValue::Number(value) => {
            Json::object([("number", ktory_core::dotnet::format_f64(*value).into())])
        }
    }
}

fn tag_fields(
    tag: &Tag,
    positional: &'static str,
    named: &'static str,
) -> [(&'static str, Json); 5] {
    let (line, column, end_line, end_column) = tag.source_range;
    [
        ("name", tag.name.as_str().into()),
        (positional, array(&tag.positional_args, argument_json)),
        (named, fields(&tag.named_args, argument_json)),
        (
            "duplicateNamedArgs",
            array(&tag.duplicate_named_args, |value| value.as_str().into()),
        ),
        (
            "sourceRange",
            Json::object([
                ("line", line.into()),
                ("column", column.into()),
                ("endLine", end_line.into()),
                ("endColumn", end_column.into()),
            ]),
        ),
    ]
}

fn step_tags(s: &Script, tags: &[TagId]) -> Json {
    array(tags, |tag| {
        Json::object(tag_fields(&s[*tag], "pos", "named"))
    })
}

fn segment_list(s: &Script, segments: &[TextSegment]) -> Json {
    array(segments, |segment| match segment {
        TextSegment::Text {
            content,
            is_literal,
        } => Json::object([
            ("kind", "text".into()),
            ("content", content.as_str().into()),
            ("isLiteral", (*is_literal).into()),
        ]),
        TextSegment::Tag(tag) => {
            let [name, positional, named, duplicates, range] =
                tag_fields(&s[*tag], "positionalArgs", "namedArgs");
            Json::object([
                ("kind", "tag".into()),
                name,
                positional,
                named,
                duplicates,
                range,
            ])
        }
        TextSegment::EndTag { name } => {
            Json::object([("kind", "endTag".into()), ("name", name.as_str().into())])
        }
    })
}

fn item_json(s: &Script, item: ItemId) -> Json {
    let item = &s[item];
    Json::object([
        ("id", item.id.as_str().into()),
        ("marker", item.marker.to_string().into()),
        ("line", item.line_number.into()),
        ("variants", strings(&item.label_variants)),
        (
            "segments",
            fields(&item.label_variant_segments, |segments| {
                segment_list(s, segments)
            }),
        ),
        ("tags", step_tags(s, &item.tags)),
        (
            "steps",
            array(&item.inline_steps, |step| step_json(s, *step)),
        ),
        (
            "target",
            optional(item.target_jump, |step| step_json(s, step)),
        ),
    ])
}

fn branch_json(s: &Script, branch: &ConditionalBranch) -> Json {
    Json::object([
        (
            "expression",
            optional(branch.expression.as_deref(), Json::from),
        ),
        ("lineNumber", branch.line_number.into()),
        ("columnNumber", branch.column_number.into()),
        ("tags", step_tags(s, &branch.tags)),
        ("steps", array(&branch.steps, |step| step_json(s, *step))),
        (
            "choiceRange",
            optional(branch.choice_range, |(start, end)| {
                Json::Array(vec![Json::number(start), Json::number(end)])
            }),
        ),
    ])
}

fn step_json(s: &Script, step: StepId) -> Json {
    let step = &s[step];
    let mut fields_json = vec![
        ("line", step.line_number.into()),
        ("column", step.source_column.into()),
        ("tags", step_tags(s, &step.tags)),
    ];
    match &step.kind {
        StepKind::Text {
            speaker,
            speaker_segments,
            text_variants,
            text_variant_segments,
            ..
        } => {
            fields_json.extend([
                ("kind", "text".into()),
                ("speaker", optional(speaker.as_deref(), Json::from)),
                ("speakerSegments", segment_list(s, speaker_segments)),
                ("variants", strings(text_variants)),
                (
                    "segments",
                    fields(text_variant_segments, |segments| segment_list(s, segments)),
                ),
            ]);
        }
        StepKind::Directive { name } => {
            fields_json.extend([("kind", "directive".into()), ("name", name.as_str().into())])
        }
        StepKind::Flow {
            flow_type,
            target_label,
        } => fields_json.extend([
            ("kind", "flow".into()),
            ("flow", format!("{flow_type:?}").into()),
            ("target", optional(target_label.as_deref(), Json::from)),
        ]),
        StepKind::Container {
            name,
            items,
            conditions,
        } => fields_json.extend([
            ("kind", "container".into()),
            ("name", name.as_str().into()),
            ("items", array(items, |item| item_json(s, *item))),
            ("conditions", array(conditions, |step| step_json(s, *step))),
        ]),
        StepKind::Conditional { branches } => fields_json.extend([
            ("kind", "conditional".into()),
            ("branches", array(branches, |branch| branch_json(s, branch))),
        ]),
    }
    Json::Object(
        fields_json
            .into_iter()
            .map(|(name, value)| (name.into(), value))
            .collect(),
    )
}

pub fn encode(s: &Script) -> Json {
    Json::object([
        (
            "fingerprint",
            optional(s.source_fingerprint.as_deref(), Json::from),
        ),
        (
            "defaultLang",
            optional(s.default_lang.as_deref(), Json::from),
        ),
        ("explicitDefault", s.has_explicit_default_lang.into()),
        ("localized", s.has_localization.into()),
        ("tagCheckDisabled", s.tag_check_disabled.into()),
        ("metadata", strings(&s.metadata)),
        (
            "speakers",
            array(&s.speakers, |speaker| {
                Json::object([
                    ("id", optional(speaker.id.as_deref(), Json::from)),
                    ("line", speaker.line_number.into()),
                    ("names", strings(&speaker.display_names)),
                    (
                        "aliases",
                        array(&speaker.aliases, |alias| alias.as_str().into()),
                    ),
                    ("tags", step_tags(s, &speaker.default_tags)),
                    (
                        "segments",
                        fields(&speaker.display_name_segments, |segments| {
                            segment_list(s, segments)
                        }),
                    ),
                ])
            }),
        ),
        (
            "blocks",
            array(&s.blocks, |block| {
                let lang = &block.declared_languages;
                Json::object([
                    ("label", block.label.as_str().into()),
                    ("isRoot", block.is_root.into()),
                    ("start", block.start_line_number.into()),
                    ("end", block.end_line_number.into()),
                    (
                        "default",
                        optional(lang.default_language.as_deref(), Json::from),
                    ),
                    (
                        "primary",
                        optional(lang.primary_language.as_deref(), Json::from),
                    ),
                    (
                        "secondary",
                        optional(lang.secondary_language.as_deref(), Json::from),
                    ),
                    ("steps", array(&block.steps, |step| step_json(s, *step))),
                ])
            }),
        ),
    ])
}
