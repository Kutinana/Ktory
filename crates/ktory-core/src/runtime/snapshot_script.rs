//! Saved positions address step lists, steps and options by section and structural path.

use super::flow::{ResumePosition, StepList};
use super::snapshot_json::{optional, write, SnapshotJson};
use super::{RuntimeError, RuntimeErrorKind};
use crate::ast::{BlockId, ItemId, Script, StepId, StepKind, TagId, TagValue, TextSegment};
use crate::dotnet::{format_f64, upper_invariant};
use crate::json::Json;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Location {
    Steps(StepList),
    Step(StepId),
    Item(ItemId),
}

pub(super) struct SnapshotScript<'a> {
    script: &'a Script,
    addresses: HashMap<Location, (BlockId, String)>,
    locations: HashMap<String, HashMap<String, Location>>,
    pub(super) items: Vec<ItemId>,
}

impl<'a> SnapshotScript<'a> {
    pub(super) fn new(script: &'a Script) -> Result<Self, RuntimeError> {
        let mut index = Self {
            script,
            addresses: HashMap::new(),
            locations: HashMap::new(),
            items: Vec::new(),
        };
        for (i, section) in script.blocks.iter().enumerate() {
            let block = BlockId(i as u32);
            let key = upper_invariant(&section.label);
            if index.locations.contains_key(&key) {
                return Err(RuntimeError::new(
                    RuntimeErrorKind::Argument,
                    format!("An item with the same key has already been added. Key: ({key}, )"),
                ));
            }
            let mut locations = HashMap::new();
            index.index_steps(block, String::new(), StepList::Block(block), &mut locations);
            index.locations.insert(key, locations);
        }
        Ok(index)
    }

    fn index_steps(
        &mut self,
        block: BlockId,
        path: String,
        list: StepList,
        locations: &mut HashMap<String, Location>,
    ) {
        for (i, &step) in list.steps(self.script).iter().enumerate() {
            let step_path = format!("{path}/{i}");
            self.add(block, &step_path, Location::Step(step), locations);
            if let StepKind::Container { items, .. } = &self.script[step].kind {
                for (j, &item) in items.iter().enumerate() {
                    let item_path = format!("{step_path}/{j}");
                    self.add(block, &item_path, Location::Item(item), locations);
                    self.index_steps(
                        block,
                        item_path + "/steps",
                        StepList::Branch(item),
                        locations,
                    );
                }
            }
        }
        self.add(block, &path, Location::Steps(list), locations);
    }

    fn add(
        &mut self,
        block: BlockId,
        path: &str,
        location: Location,
        locations: &mut HashMap<String, Location>,
    ) {
        if let std::collections::hash_map::Entry::Vacant(entry) = self.addresses.entry(location) {
            entry.insert((block, path.into()));
            if let Location::Item(item) = location {
                self.items.push(item);
            }
        }
        locations.insert(path.into(), location);
    }

    fn kind(&self, location: Location) -> String {
        match location {
            Location::Steps(_) => "step list".into(),
            Location::Item(item) => format!("option {}", self.script[item].marker),
            Location::Step(step) => match &self.script[step].kind {
                StepKind::Text { .. } => "TextStep".into(),
                StepKind::Directive { .. } => "DirectiveStep".into(),
                StepKind::Container { .. } => "ContainerStep".into(),
                StepKind::Flow { flow_type, .. } => format!("flow {flow_type:?}"),
            },
        }
    }

    pub(super) fn reference(&self, location: Option<Location>) -> Result<Json, RuntimeError> {
        let Some(location) = location else {
            return Ok(Json::Null);
        };
        let (block, path) = self.addresses.get(&location).ok_or_else(|| {
            RuntimeError::control_flow(
                "A session position no longer belongs to the current script.",
            )
        })?;
        Ok(Json::object([
            ("section", self.script[*block].label.as_str().into()),
            ("path", path.as_str().into()),
            ("kind", self.kind(location).into()),
        ]))
    }

    fn resolve<T>(
        &self,
        value: &SnapshotJson<'_>,
        cast: impl FnOnce(Location) -> Option<T>,
    ) -> Result<Option<T>, RuntimeError> {
        if value.is_null() {
            return Ok(None);
        }
        let section_field = value.field("section")?;
        let section = section_field.string()?;
        let path = value.field("path")?.string()?;
        let kind = value.field("kind")?.string()?;
        let location = self
            .locations
            .get(&upper_invariant(section))
            .filter(|_| section_field.unpaired_units().is_none())
            .and_then(|locations| locations.get(path))
            .ok_or_else(|| {
                value.error(format!(
                    "section '{section}', path '{path}' ({kind}) was not found"
                ))
            })?;
        let actual_kind = self.kind(*location);
        match cast(*location) {
            Some(result) if kind == actual_kind => Ok(Some(result)),
            _ => Err(value.error(format!(
                "section '{section}', path '{path}' expected {kind}, found {actual_kind}"
            ))),
        }
    }

    pub(super) fn resolve_step(
        &self,
        value: &SnapshotJson<'_>,
        matches: impl FnOnce(&StepKind) -> bool,
    ) -> Result<Option<StepId>, RuntimeError> {
        self.resolve(value, |location| match location {
            Location::Step(step) if matches(&self.script[step].kind) => Some(step),
            _ => None,
        })
    }

    pub(super) fn require_step(
        &self,
        value: &SnapshotJson<'_>,
        matches: impl FnOnce(&StepKind) -> bool,
    ) -> Result<StepId, RuntimeError> {
        require(value, self.resolve_step(value, matches)?)
    }

    pub(super) fn require_item(&self, value: &SnapshotJson<'_>) -> Result<ItemId, RuntimeError> {
        require(
            value,
            self.resolve(value, |location| match location {
                Location::Item(item) => Some(item),
                _ => None,
            })?,
        )
    }

    pub(super) fn cursor(&self, list: StepList, index: usize) -> Result<Json, RuntimeError> {
        let steps = list.steps(self.script);
        let previous = index
            .checked_sub(1)
            .map(|i| self.kind(Location::Step(steps[i])));
        let next = steps
            .get(index)
            .map(|&step| self.kind(Location::Step(step)));
        Ok(Json::object([
            ("steps", self.reference(Some(Location::Steps(list)))?),
            ("index", index.into()),
            ("previous", optional(previous)),
            ("next", optional(next)),
        ]))
    }

    pub(super) fn resolve_cursor(
        &self,
        cursor: &SnapshotJson<'_>,
    ) -> Result<ResumePosition, RuntimeError> {
        let reference = cursor.field("steps")?;
        let list = require(
            &reference,
            self.resolve(&reference, |location| match location {
                Location::Steps(list) => Some(list),
                _ => None,
            })?,
        )?;
        let section = reference.field("section")?.string()?;
        let path = reference.field("path")?.string()?;
        let index = cursor.field("index")?.int(0, i32::MAX)? as usize;
        let previous = cursor.field("previous")?.optional_string()?;
        let next = cursor.field("next")?.optional_string()?;
        let steps = list.steps(self.script);
        let actual_previous = index
            .checked_sub(1)
            .and_then(|i| steps.get(i))
            .map(|&step| self.kind(Location::Step(step)));
        let actual_next = steps
            .get(index)
            .map(|&step| self.kind(Location::Step(step)));
        if index > steps.len()
            || previous != actual_previous.as_deref()
            || next.is_some_and(|kind| Some(kind) != actual_next.as_deref())
        {
            return Err(cursor.error(format!(
                "section '{section}', path '{path}', cursor {index} no longer matches (expected {} before and {} after the cursor)",
                previous.unwrap_or("start"),
                next.unwrap_or("end"),
            )));
        }
        let block = self
            .script
            .find_block(section)
            // C# indexes the original block dictionary after resolving the uppercase key.
            .ok_or_else(|| {
                RuntimeError::execution(format!(
                    "The given key '{section}' was not present in the dictionary."
                ))
            })?;
        Ok(ResumePosition {
            block,
            steps: list,
            index,
            auto_policy: None,
        })
    }

    // Include both the normalized source hash and the effective, bound AST.
    pub(super) fn fingerprint(&self) -> String {
        let file = self.script;
        let speakers = file.speakers.iter().map(|speaker| {
            let mut aliases = speaker
                .aliases
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>();
            aliases.sort_by(|a, b| ordinal(a, b));
            Json::Array(vec![
                optional(speaker.id.as_deref()),
                speaker.line_number.into(),
                array(aliases.into_iter().map(Json::from)),
                values(&speaker.display_names),
                self.tags(&speaker.default_tags),
            ])
        });
        let mut blocks: Vec<_> = file.blocks.iter().collect();
        blocks.sort_by(|a, b| ordinal(&a.label, &b.label));
        let blocks = blocks.into_iter().map(|block| {
            let languages = &block.declared_languages;
            Json::Array(vec![
                block.label.as_str().into(),
                block.label.as_str().into(),
                block.is_root.into(),
                block.start_line_number.into(),
                block.end_line_number.into(),
                optional(languages.default_language.as_deref()),
                optional(languages.primary_language.as_deref()),
                optional(languages.secondary_language.as_deref()),
                self.describe_steps(&block.steps),
            ])
        });
        let json = Json::Array(vec![
            optional(file.source_fingerprint.as_deref()),
            optional(file.default_lang.as_deref()),
            file.has_explicit_default_lang.into(),
            file.tag_check_disabled.into(),
            array(speakers),
            array(blocks),
        ]);
        crate::sha256::hex_digest(write(&json).as_bytes())
    }

    fn describe_steps(&self, steps: &[StepId]) -> Json {
        array(steps.iter().map(|&step| self.describe(step)))
    }

    fn describe(&self, step_id: StepId) -> Json {
        let step = &self.script[step_id];
        let contents = match &step.kind {
            StepKind::Text {
                speaker,
                text_variants,
                text_variant_segments,
                ..
            } => Json::Array(vec![
                optional(speaker.as_deref()),
                values(text_variants),
                segments(text_variant_segments),
            ]),
            StepKind::Directive { name } => name.as_str().into(),
            StepKind::Flow { target_label, .. } => optional(target_label.as_deref()),
            StepKind::Container { name, items } => Json::Array(vec![
                name.as_str().into(),
                array(items.iter().map(|&id| {
                    let item = &self.script[id];
                    Json::Array(vec![
                        item.marker.to_string().into(),
                        item.line_number.into(),
                        optional(item.guard_condition.as_deref()),
                        self.tags(&item.tags),
                        values(&item.label_variants),
                        segments(&item.label_variant_segments),
                        optional(item.target_jump.map(|target| self.describe(target))),
                        self.describe_steps(&item.inline_steps),
                    ])
                })),
            ]),
        };
        Json::Array(vec![
            self.kind(Location::Step(step_id)).into(),
            step.line_number.into(),
            optional(step.guard_condition.as_deref()),
            self.tags(&step.tags),
            contents,
        ])
    }

    fn tags(&self, tags: &[TagId]) -> Json {
        array(tags.iter().map(|&id| {
            let tag = &self.script[id];
            Json::Array(vec![
                tag.name.as_str().into(),
                array(tag.positional_args.iter().map(argument)),
                array(
                    tag.named_args
                        .iter()
                        .map(|(key, value)| pair(key, argument(value))),
                ),
            ])
        }))
    }
}

fn require<T>(value: &SnapshotJson<'_>, result: Option<T>) -> Result<T, RuntimeError> {
    result.ok_or_else(|| value.error("missing script location"))
}

pub(super) fn ordinal(a: &str, b: &str) -> std::cmp::Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

pub(super) fn array(values: impl IntoIterator<Item = Json>) -> Json {
    Json::Array(values.into_iter().collect())
}

fn pair(key: &str, value: Json) -> Json {
    Json::Array(vec![key.into(), value])
}

fn values(values: &[(String, String)]) -> Json {
    array(
        values
            .iter()
            .map(|(key, value)| pair(key, value.as_str().into())),
    )
}

fn segments(segments: &[(String, Vec<TextSegment>)]) -> Json {
    array(segments.iter().map(|(key, values)| {
        pair(
            key,
            array(
                values
                    .iter()
                    .map(|part| pair(&part.content, part.is_literal.into())),
            ),
        )
    }))
}

fn argument(value: &TagValue) -> Json {
    let (kind, text) = match value {
        TagValue::String(value) => ("System.String", value.clone()),
        TagValue::Bool(value) => (
            "System.Boolean",
            if *value { "True" } else { "False" }.into(),
        ),
        TagValue::Integer(value) => ("System.Int64", value.to_string()),
        TagValue::Number(value) => ("System.Double", format_f64(*value)),
    };
    pair(kind, text.into())
}
