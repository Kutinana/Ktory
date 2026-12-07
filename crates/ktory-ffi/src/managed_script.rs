//! Import the public managed AST for standalone KtorySequencer(KtoryFile) callers.
//! All arena references are allocated here; input can only express a tree.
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
fn optional(j: &Json, k: &str) -> Result<Option<String>> {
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
fn segments(j: &Json) -> Result<Vec<(String, Vec<TextSegment>)>> {
    map(field(j, "segments")?, |v| {
        list(v)?
            .iter()
            .map(|s| {
                Ok(TextSegment {
                    content: string(s, "content")?,
                    is_literal: flag(s, "literal")?,
                })
            })
            .collect()
    })
}
fn argument(j: &Json) -> Result<TagValue> {
    match j {
        Json::Bool(v) => Ok(TagValue::Bool(*v)),
        Json::String(v) => Ok(TagValue::String(v.clone())),
        Json::Number(v) => v
            .parse()
            .map(TagValue::Integer)
            .or_else(|_| v.parse().map(TagValue::Number))
            .map_err(|_| "Invalid tag number".into()),
        _ => Err("Invalid tag argument".into()),
    }
}
fn tags(s: &mut Script, j: &Json) -> Result<Vec<TagId>> {
    list(field(j, "tags")?)?
        .iter()
        .map(|v| {
            let id = TagId(s.tags.len() as u32);
            s.tags.push(Tag {
                name: string(v, "name")?,
                positional_args: list(field(v, "pos")?)?
                    .iter()
                    .map(argument)
                    .collect::<Result<_>>()?,
                named_args: map(field(v, "named")?, argument)?,
                ..Tag::default()
            });
            Ok(id)
        })
        .collect()
}
fn steps(s: &mut Script, j: &Json, block: BlockId) -> Result<Vec<StepId>> {
    list(field(j, "steps")?)?
        .iter()
        .map(|v| step(s, v, block))
        .collect()
}
fn step(s: &mut Script, j: &Json, block: BlockId) -> Result<StepId> {
    let kind = match string(j, "kind")?.as_str() {
        "text" => StepKind::Text {
            speaker: optional(j, "speaker")?,
            text_variants: variants(j, "variants")?,
            text_variant_segments: segments(j)?,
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
            target_label: optional(j, "target")?,
        },
        "container" => StepKind::Container {
            name: string(j, "name")?,
            items: list(field(j, "items")?)?
                .iter()
                .map(|v| item(s, v, block))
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
        guard_column: num(j, "column")?,
        guard_condition: optional(j, "guard")?,
        guard_expression_source: optional(j, "expression")?,
        lexical_auto_policy: None,
    });
    Ok(id)
}
fn item(s: &mut Script, j: &Json, block: BlockId) -> Result<ItemId> {
    let inline_steps = steps(s, j, block)?;
    let target_jump = match field(j, "target")? {
        Json::Null => None,
        t => Some(step(s, t, block)?),
    };
    let tags = tags(s, j)?;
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
        guard_column: num(j, "column")?,
        guard_condition: optional(j, "guard")?,
        guard_expression_source: optional(j, "expression")?,
        tags,
        label_variants: variants(j, "variants")?,
        label_variant_segments: segments(j)?,
        inline_steps,
        target_jump,
    });
    Ok(id)
}

pub fn decode(j: &Json) -> Result<Script> {
    let mut s = Script {
        source_fingerprint: optional(j, "fingerprint")?,
        default_lang: optional(j, "defaultLang")?,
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
        s.speakers.push(Speaker {
            id: optional(v, "id")?,
            line_number: num(v, "line")?,
            aliases,
            display_names: variants(v, "names")?,
            default_tags,
        });
    }
    let blocks = list(field(j, "blocks")?)?;
    if blocks.is_empty() || !flag(&blocks[0], "isRoot")? {
        return Err("Missing root section".into());
    }
    let header = SectionLanguages {
        default_language: optional(&blocks[0], "default")?,
        primary_language: optional(&blocks[0], "primary")?,
        secondary_language: optional(&blocks[0], "secondary")?,
    };
    for v in blocks {
        let block = BlockId(s.blocks.len() as u32);
        let steps = steps(&mut s, v, block)?;
        let declared_languages = SectionLanguages {
            default_language: optional(v, "default")?,
            primary_language: optional(v, "primary")?,
            secondary_language: optional(v, "secondary")?,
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
