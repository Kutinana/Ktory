//! Saved positions address step lists, steps and options by section and structural path.

use super::flow::{FlowTargets, ResumePosition, StepList};
use super::snapshot_fingerprint::{fingerprint, step_kind};
use super::snapshot_json::{optional, SnapshotJson};
use super::snapshot_migration::Migration;
use super::RuntimeError;
use crate::ast::{BlockId, ItemId, Script, StepId, StepKind};
use crate::dotnet::ordinal_ignore_case_key;
use crate::json::Json;
use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt::Write;
use std::sync::OnceLock;

#[derive(Clone, Copy)]
pub(super) enum Location {
    Steps(StepList),
    Conditions(StepId),
    Branches(StepId),
    ConditionalBranch(StepId, usize),
    Step(StepId),
    Item(ItemId),
}

#[derive(Clone, Copy)]
struct StepAddress {
    list: StepList,
    index: usize,
}

#[derive(Clone, Copy)]
struct ItemAddress {
    container: StepId,
    index: usize,
    order: usize,
}

#[derive(Default)]
pub(super) struct SnapshotMetadata {
    fingerprint: OnceLock<String>,
    addresses: OnceLock<SnapshotAddresses>,
}

impl SnapshotMetadata {
    pub(super) fn fingerprint(&self, script: &Script) -> &str {
        // The sequencer owns the finalized script. The first save or restore
        // pays for v1's whole-script fingerprint, without delaying story load.
        self.fingerprint.get_or_init(|| fingerprint(script))
    }

    fn addresses(&self, script: &Script) -> &SnapshotAddresses {
        self.addresses
            .get_or_init(|| SnapshotAddresses::new(script))
    }
}

struct SnapshotAddresses {
    steps: Vec<Option<StepAddress>>,
    items: Vec<Option<ItemAddress>>,
    items_by_id: OnceLock<HashMap<String, Vec<ItemId>>>,
}

impl SnapshotAddresses {
    fn new(script: &Script) -> Self {
        let mut addresses = Self {
            steps: vec![None; script.steps.len()],
            items: vec![None; script.items.len()],
            items_by_id: OnceLock::new(),
        };
        let mut next_item_order = 0;
        for index in 0..script.blocks.len() {
            addresses.index_list(
                script,
                StepList::Block(BlockId(index as u32)),
                &mut next_item_order,
            );
        }
        addresses
    }

    fn items_by_id(&self, script: &Script) -> &HashMap<String, Vec<ItemId>> {
        self.items_by_id.get_or_init(|| {
            let mut index = HashMap::<_, Vec<_>>::new();
            for (id, address) in self.items.iter().enumerate() {
                if address.is_some() {
                    index
                        .entry(ordinal_ignore_case_key(&script.items[id].id))
                        .or_default()
                        .push(ItemId(id as u32));
                }
            }
            index
        })
    }

    fn index_list(&mut self, script: &Script, list: StepList, next_item_order: &mut usize) {
        // Keep the first DFS address when a manually constructed script reuses
        // a step or an option in multiple places. Restore also accepts aliases.
        for (index, &step) in list.steps(script).iter().enumerate() {
            self.index_step(script, step, list, index, next_item_order);
        }
    }

    fn index_step(
        &mut self,
        script: &Script,
        step: StepId,
        list: StepList,
        index: usize,
        next_item_order: &mut usize,
    ) {
        let address = &mut self.steps[step.0 as usize];
        if address.is_some() {
            return;
        }
        *address = Some(StepAddress { list, index });
        match &script[step].kind {
            StepKind::Container {
                items, conditions, ..
            } => {
                for (index, &item) in items.iter().enumerate() {
                    let address = &mut self.items[item.0 as usize];
                    if address.is_some() {
                        continue;
                    }
                    *address = Some(ItemAddress {
                        container: step,
                        index,
                        order: *next_item_order,
                    });
                    *next_item_order += 1;
                    self.index_list(script, StepList::Branch(item), next_item_order);
                }
                for (index, &group) in conditions.iter().enumerate() {
                    self.index_step(
                        script,
                        group,
                        StepList::ChoiceConditions(step),
                        index,
                        next_item_order,
                    );
                }
            }
            StepKind::Conditional { branches } => {
                for index in 0..branches.len() {
                    self.index_list(
                        script,
                        StepList::ConditionalBranch(step, index),
                        next_item_order,
                    );
                }
            }
            _ => {}
        }
    }
}

pub(super) struct SnapshotScript<'a> {
    script: &'a Script,
    flow_targets: &'a FlowTargets,
    metadata: &'a SnapshotMetadata,
    pub(super) migration: Option<Migration>,
}

impl<'a> SnapshotScript<'a> {
    pub(super) fn new(
        script: &'a Script,
        flow_targets: &'a FlowTargets,
        metadata: &'a SnapshotMetadata,
    ) -> Self {
        Self {
            script,
            flow_targets,
            metadata,
            migration: None,
        }
    }

    pub(super) fn items_with_id(&self, id: &str) -> Option<&[ItemId]> {
        self.metadata
            .addresses(self.script)
            .items_by_id(self.script)
            .get(&ordinal_ignore_case_key(id))
            .map(Vec::as_slice)
    }

    pub(super) fn item_order(&self, item: ItemId) -> usize {
        self.metadata.addresses(self.script).items[item.0 as usize]
            .expect("indexed option")
            .order
    }

    fn append_path(&self, location: Location, path: &mut String) -> Option<BlockId> {
        match location {
            Location::Steps(StepList::Block(block)) => {
                self.script.blocks.get(block.0 as usize)?;
                Some(block)
            }
            Location::Steps(StepList::Branch(item)) => {
                let block = self.append_path(Location::Item(item), path)?;
                path.push_str("/steps");
                Some(block)
            }
            Location::Steps(StepList::ChoiceConditions(step)) | Location::Conditions(step) => {
                let block = self.append_path(Location::Step(step), path)?;
                path.push_str("/conditions");
                Some(block)
            }
            Location::Steps(StepList::ConditionalBranch(step, index)) => {
                let block = self.append_path(Location::ConditionalBranch(step, index), path)?;
                path.push_str("/steps");
                Some(block)
            }
            Location::Branches(step) => {
                let block = self.append_path(Location::Step(step), path)?;
                path.push_str("/branches");
                Some(block)
            }
            Location::ConditionalBranch(step, index) => {
                let block = self.append_path(Location::Branches(step), path)?;
                write!(path, "/{index}").expect("writing to String is infallible");
                Some(block)
            }
            Location::Step(step) => {
                let address = self
                    .metadata
                    .addresses(self.script)
                    .steps
                    .get(step.0 as usize)
                    .copied()
                    .flatten()?;
                let block = self.append_path(Location::Steps(address.list), path)?;
                write!(path, "/{}", address.index).expect("writing to String is infallible");
                Some(block)
            }
            Location::Item(item) => {
                let address = self
                    .metadata
                    .addresses(self.script)
                    .items
                    .get(item.0 as usize)
                    .copied()
                    .flatten()?;
                let block = self.append_path(Location::Step(address.container), path)?;
                write!(path, "/{}", address.index).expect("writing to String is infallible");
                Some(block)
            }
        }
    }

    fn at_path(&self, block: BlockId, path: &str) -> Option<Location> {
        let mut location = Location::Steps(StepList::Block(block));
        let Some(path) = path.strip_prefix('/') else {
            return path.is_empty().then_some(location);
        };
        for component in path.split('/') {
            location = match location {
                Location::Steps(list) => {
                    Location::Step(*list.steps(self.script).get(path_index(component)?)?)
                }
                Location::Step(step) => match &self.script[step].kind {
                    StepKind::Container { .. } if component == "conditions" => {
                        Location::Conditions(step)
                    }
                    StepKind::Container { items, .. } => {
                        Location::Item(*items.get(path_index(component)?)?)
                    }
                    StepKind::Conditional { .. } if component == "branches" => {
                        Location::Branches(step)
                    }
                    _ => return None,
                },
                Location::Conditions(step) => Location::Step(
                    *self.script[step]
                        .container_conditions()
                        .get(path_index(component)?)?,
                ),
                Location::Branches(step) => {
                    let index = path_index(component)?;
                    self.script[step].conditional_branches().get(index)?;
                    Location::ConditionalBranch(step, index)
                }
                Location::ConditionalBranch(step, index) if component == "steps" => {
                    Location::Steps(StepList::ConditionalBranch(step, index))
                }
                Location::ConditionalBranch(..) => return None,
                Location::Item(item) if component == "steps" => {
                    Location::Steps(StepList::Branch(item))
                }
                Location::Item(_) => return None,
            };
        }
        Some(location)
    }

    fn kind(&self, location: Location) -> Cow<'static, str> {
        match location {
            Location::Steps(_) => Cow::Borrowed("step list"),
            Location::Item(item) => Cow::Owned(format!("option {}", self.script[item].marker)),
            Location::Step(step) => Cow::Borrowed(step_kind(&self.script[step].kind)),
            Location::Conditions(_) => Cow::Borrowed("choice conditions"),
            Location::Branches(_) => Cow::Borrowed("conditional branches"),
            Location::ConditionalBranch(..) => Cow::Borrowed("conditional branch"),
        }
    }

    pub(super) fn reference(&self, location: Option<Location>) -> Result<Json, RuntimeError> {
        let Some(location) = location else {
            return Ok(Json::Null);
        };
        let mut path = String::new();
        let block = self.append_path(location, &mut path).ok_or_else(|| {
            RuntimeError::control_flow(
                "A session position no longer belongs to the current script.",
            )
        })?;
        let mut fields = vec![
            ("section", self.script[block].label.as_str().into()),
            ("path", path.into()),
            ("kind", self.kind(location).into_owned().into()),
        ];
        if let Some(file) = self.script.block_file_path(block) {
            fields.push(("filePath", file.into()));
        }
        Ok(Json::Object(
            fields
                .into_iter()
                .map(|(key, value)| (key.into(), value))
                .collect(),
        ))
    }

    fn resolve<T>(
        &self,
        value: &SnapshotJson<'_>,
        cast: impl FnOnce(BlockId, Location) -> Option<T>,
    ) -> Result<Option<T>, RuntimeError> {
        if value.is_null() {
            return Ok(None);
        }
        let section_field = value.field("section")?;
        let section = section_field.string()?;
        let path = value.field("path")?.string()?;
        let kind = value.field("kind")?.string()?;
        let file = value.find_field("filePath")?;
        let block = match (self.script.project_layout(), file.as_ref()) {
            (Some(project), Some(file)) if file.unpaired_units().is_none() => {
                project.find(file.string()?, section)
            }
            (None, None) => self.flow_targets.find_block(section),
            _ => None,
        };
        let mapped;
        let path = if let Some(migration) = &self.migration {
            let file = file
                .map(|field| field.string())
                .transpose()?
                .unwrap_or_default();
            mapped = migration
                .resolve(file, section, path, kind)
                .ok_or_else(|| {
                    value.error(format!(
                    "no unambiguous release mapping for '{file}#{section}' path '{path}' ({kind})"
                ))
                })?;
            &mapped
        } else {
            path
        };
        let (block, location) = block
            .filter(|_| section_field.unpaired_units().is_none())
            .and_then(|block| Some((block, self.at_path(block, path)?)))
            .ok_or_else(|| {
                value.error(format!(
                    "section '{section}', path '{path}' ({kind}) was not found"
                ))
            })?;
        let actual_kind = self.kind(location);
        match cast(block, location) {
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
        self.resolve(value, |_, location| match location {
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
            self.resolve(value, |_, location| match location {
                Location::Item(item) => Some(item),
                _ => None,
            })?,
        )
    }

    pub(super) fn cursor(&self, list: StepList, index: usize) -> Result<Json, RuntimeError> {
        let steps = list.steps(self.script);
        let previous = index
            .checked_sub(1)
            .map(|i| step_kind(&self.script[steps[i]].kind));
        let next = steps
            .get(index)
            .map(|&step| step_kind(&self.script[step].kind));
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
        let (block, list) = require(
            &reference,
            self.resolve(&reference, |block, location| match location {
                Location::Steps(list) => Some((block, list)),
                _ => None,
            })?,
        )?;
        let section = reference.field("section")?.string()?;
        let path = reference.field("path")?.string()?;
        let index = cursor.field("index")?.int(0, i32::MAX)? as usize;
        let previous = cursor.field("previous")?.optional_string()?;
        let next = cursor.field("next")?.optional_string()?;
        let index = if let Some(migration) = &self.migration {
            let file = self.script.block_file_path(block).unwrap_or_default();
            migration.cursor(file, section, path, index, previous, next).ok_or_else(|| {
                cursor.error(format!(
                    "no unambiguous release mapping for '{file}#{section}' path '{path}' cursor {index}"
                ))
            })?
        } else {
            index
        };
        let steps = list.steps(self.script);
        let actual_previous = index
            .checked_sub(1)
            .and_then(|i| steps.get(i))
            .map(|&step| step_kind(&self.script[step].kind));
        let actual_next = steps
            .get(index)
            .map(|&step| step_kind(&self.script[step].kind));
        if index > steps.len()
            || previous != actual_previous
            || (self.migration.is_none() && next.is_some_and(|kind| Some(kind) != actual_next))
        {
            return Err(cursor.error(format!(
                "section '{section}', path '{path}', cursor {index} no longer matches (expected {} before and {} after the cursor)",
                previous.unwrap_or("start"),
                next.unwrap_or("end"),
            )));
        }
        Ok(ResumePosition {
            block,
            steps: list,
            index,
            auto_policy: None,
        })
    }
}

pub(super) fn path_index(text: &str) -> Option<usize> {
    if text == "0" || (!text.starts_with('0') && text.bytes().all(|byte| byte.is_ascii_digit())) {
        return text.parse().ok();
    }
    None
}

fn require<T>(value: &SnapshotJson<'_>, result: Option<T>) -> Result<T, RuntimeError> {
    result.ok_or_else(|| value.error("missing script location"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_keep_the_first_dfs_path_and_resolve_reused_subtrees() {
        let mut script =
            crate::parse("#choice\n  * [Once]\n    : first\n=== Annex ===\n  : other").unwrap();
        let shared = script[BlockId(0)].steps[0];
        script[BlockId(1)].steps.push(shared);
        let item = ItemId(0);
        let step = script[item].inline_steps[0];
        let metadata = SnapshotMetadata::default();
        let targets = FlowTargets::new(&script);
        let snapshot = SnapshotScript::new(&script, &targets, &metadata);

        assert!(matches!(
            snapshot.at_path(BlockId(1), "/1/0/steps/0"),
            Some(Location::Step(found)) if found == step
        ));
        assert!(metadata.addresses.get().is_none());
        let reference = snapshot.reference(Some(Location::Step(step))).unwrap();
        assert_eq!(
            reference.get("section").and_then(Json::as_str),
            Some("root")
        );
        assert_eq!(
            reference.get("path").and_then(Json::as_str),
            Some("/0/0/steps/0")
        );
        assert!(metadata
            .addresses
            .get()
            .unwrap()
            .items_by_id
            .get()
            .is_none());
        assert_eq!(
            snapshot.items_with_id(&script[item].id),
            Some([item].as_slice())
        );
        for malformed in [
            "/01/0/steps/0",
            "/+1/0/steps/0",
            "/1/0/steps/0/",
            "/1/0//0",
            "/1/0/0",
        ] {
            assert!(
                snapshot.at_path(BlockId(1), malformed).is_none(),
                "{malformed}"
            );
        }
    }
}
