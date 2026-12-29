//! Release artifacts are generated from settled scripts, never on each save.
//! A baseline describes lists in parent-first order. A shipped map contains
//! only old kinds, indices and list addresses. The runtime never diffs prose.

use super::snapshot_fingerprint::{option_key, step_key};
use super::{RuntimeError, Sequencer};
use crate::ast::{BlockId, Script, StepId, StepKind};
use crate::json::Json;
use crate::sha256::hex_digest;
use std::collections::{HashMap, HashSet};

type Result<T> = std::result::Result<T, RuntimeError>;
type Address = (String, String, String);

struct Group {
    parent: String,
    suffix: String,
    keys: Vec<String>,
}

fn groups(script: &Script, parent: String, suffix: &str, steps: &[StepId], lists: &mut Vec<Group>) {
    let path = format!("{parent}{suffix}");
    lists.push(Group {
        parent,
        suffix: suffix.into(),
        keys: steps.iter().map(|&id| step_key(script, id)).collect(),
    });
    for (index, &id) in steps.iter().enumerate() {
        match &script[id].kind {
            StepKind::Container {
                items, conditions, ..
            } => {
                lists.push(Group {
                    parent: format!("{path}/{index}"),
                    suffix: String::new(),
                    keys: items.iter().map(|&id| option_key(script, id)).collect(),
                });
                for (option, &item) in items.iter().enumerate() {
                    groups(
                        script,
                        format!("{path}/{index}/{option}"),
                        "/steps",
                        &script[item].inline_steps,
                        lists,
                    );
                }
                if !conditions.is_empty() {
                    groups(
                        script,
                        format!("{path}/{index}"),
                        "/conditions",
                        conditions,
                        lists,
                    );
                }
            }
            StepKind::Conditional { branches } => {
                for (branch, data) in branches.iter().enumerate() {
                    groups(
                        script,
                        format!("{path}/{index}"),
                        &format!("/branches/{branch}/steps"),
                        &data.steps,
                        lists,
                    );
                }
            }
            _ => {}
        }
    }
}

fn invalid() -> RuntimeError {
    RuntimeError::snapshot("Invalid or incompatible Ktory release baseline or migration map.")
}

fn field<'a>(json: &'a Json, name: &str) -> Result<&'a str> {
    json.get(name).and_then(Json::as_str).ok_or_else(invalid)
}

// Check the whole artifact, including the fingerprint pair, before resolving
// anything. This detects accidental truncation or edits, not authenticity.
fn encode(from: &str, to: &str, lists: Vec<Json>) -> String {
    let data = Json::object([
        ("version", 1.into()),
        ("from", from.into()),
        ("to", to.into()),
        ("lists", Json::Array(lists)),
    ]);
    let checksum = hex_digest(data.stringify().as_bytes());
    Json::object([("data", data), ("checksum", checksum.into())]).stringify()
}

fn decode(text: &str) -> Result<Json> {
    let json = Json::parse(text).map_err(|_| invalid())?;
    let data = json.get("data").ok_or_else(invalid)?;
    let from = field(data, "from")?;
    if data.get("version") != Some(&1.into())
        || from.len() != 64
        || !from.bytes().all(|c| c.is_ascii_hexdigit())
        || field(&json, "checksum")? != hex_digest(data.stringify().as_bytes())
    {
        return Err(invalid());
    }
    Ok(json)
}

type ListRow<'a> = (&'a str, &'a str, &'a str, &'a str, &'a [Json]);

fn rows(json: &Json) -> Result<impl Iterator<Item = Result<ListRow<'_>>>> {
    let lists = json
        .get("data")
        .and_then(|data| data.get("lists"))
        .and_then(Json::as_array)
        .ok_or_else(invalid)?;
    Ok(lists.iter().map(|list| {
        let Some([Json::String(file), Json::String(section), Json::String(path), Json::String(suffix), Json::Array(entries)]) = list.as_array() else {
            return Err(invalid());
        };
        Ok((file.as_str(), section.as_str(), path.as_str(), suffix.as_str(), entries.as_slice()))
    }))
}

impl Sequencer {
    /// Identifies the same effective script as the snapshot v1 header.
    pub fn script_fingerprint(&self) -> &str {
        self.snapshot_metadata.fingerprint(&self.script)
    }

    fn release_lists(&self) -> impl Iterator<Item = (&str, &str, Group)> {
        self.script
            .blocks
            .iter()
            .enumerate()
            .flat_map(|(index, block)| {
                let file = self
                    .script
                    .block_file_path(BlockId(index as u32))
                    .unwrap_or_default();
                let mut lists = Vec::new();
                groups(&self.script, String::new(), "", &block.steps, &mut lists);
                lists
                    .into_iter()
                    .map(move |group| (file, block.label.as_str(), group))
            })
    }

    /// Archive once per release. Does not require a started session.
    pub fn export_release_baseline(&self) -> String {
        let lists = self
            .release_lists()
            .map(|(file, section, group)| {
                Json::Array(vec![
                    file.into(),
                    section.into(),
                    group.parent.into(),
                    group.suffix.into(),
                    Json::Array(group.keys.into_iter().map(Json::from).collect()),
                ])
            })
            .collect();
        encode(self.script_fingerprint(), "", lists)
    }

    /// Build a direct old-release to current-release map, even across skipped releases.
    pub fn build_snapshot_migration(&self, baseline: &str) -> Result<String> {
        let baseline = decode(baseline)?;
        let data = baseline.get("data").ok_or_else(invalid)?;
        if !field(data, "to")?.is_empty() {
            return Err(invalid());
        }
        let current: HashMap<Address, _> = self
            .release_lists()
            .map(|(file, section, group)| {
                (
                    (file.into(), section.into(), group.parent + &group.suffix),
                    group.keys,
                )
            })
            .collect();
        let mut matched = Migration::default();
        let mut lists = Vec::new();
        for row in rows(&baseline)? {
            let (file, section, parent, suffix, entries) = row?;
            let path = format!("{parent}{suffix}");
            let target = if parent.is_empty() {
                String::new()
            } else if let Some(mapped) = matched.node(file, section, parent, None) {
                mapped + suffix
            } else {
                continue;
            };
            let Some(new) = current.get(&(file.into(), section.into(), target.clone())) else {
                continue;
            };
            let old: Vec<_> = entries
                .iter()
                .map(|entry| entry.as_str().ok_or_else(invalid))
                .collect::<Result<_>>()?;
            let indices = align(&old, new);
            let mut positions = Vec::with_capacity(indices.len());
            let mut encoded = Vec::with_capacity(indices.len());
            for (key, index) in old.iter().zip(indices) {
                let (kind, _) = key.split_once(':').ok_or_else(invalid)?;
                positions.push((kind.to_owned(), index));
                encoded.push(Json::Array(vec![
                    kind.into(),
                    index.map_or(Json::Null, Json::from),
                ]));
            }
            lists.push(Json::Array(vec![
                file.into(),
                section.into(),
                path.as_str().into(),
                target.as_str().into(),
                Json::Array(encoded),
            ]));
            matched.insert(
                (file.into(), section.into(), path),
                List { target, positions },
            )?;
        }
        Ok(encode(
            field(data, "from")?,
            self.script_fingerprint(),
            lists,
        ))
    }
}

fn unique<'a>(keys: impl Iterator<Item = &'a str>) -> HashMap<&'a str, Option<usize>> {
    let mut index = HashMap::new();
    for (i, key) in keys.enumerate() {
        index
            .entry(key)
            .and_modify(|entry| *entry = None)
            .or_insert(Some(i));
    }
    index
}

fn align(old: &[&str], new: &[String]) -> Vec<Option<usize>> {
    let before = unique(old.iter().copied());
    let after = unique(new.iter().map(String::as_str));
    let mut result: Vec<_> = old
        .iter()
        .map(|key| before[key].and_then(|_| after.get(key).copied().flatten()))
        .collect();
    // An unguarded menu can grow. Require an unambiguous header in both
    // scopes and preservation of every old option. load_choice still rejects
    // additions interleaved with the pending visible prefix.
    if old.iter().any(|key| key.contains('/')) {
        let old_headers = unique(old.iter().map(|key| key.split('/').next().unwrap()));
        let new_headers = unique(new.iter().map(|key| key.split('/').next().unwrap()));
        for (i, key) in old.iter().enumerate() {
            let Some((name, items)) = key.split_once('/') else {
                continue;
            };
            let Some(Some(j)) = new_headers.get(name) else {
                continue;
            };
            if result[i].is_some() || old_headers[name].is_none() {
                continue;
            }
            let Some((_, candidates)) = new[*j].split_once('/') else {
                continue;
            };
            let mut options: HashSet<_> = candidates.split('/').collect();
            if items.split('/').all(|item| options.remove(item)) && !options.is_empty() {
                result[i] = Some(*j);
            }
        }
    }
    // Repeated lines are safe only as a whole, unchanged interval bounded
    // by the same anchors (including list boundaries). Never pair by rank.
    let mut start = 0;
    for end in 0..=old.len() {
        if end < old.len() && result[end].is_none() {
            continue;
        }
        let left = if start == 0 {
            0
        } else {
            result[start - 1].unwrap() + 1
        };
        let right = result.get(end).copied().flatten().unwrap_or(new.len());
        if start < end
            && new
                .get(left..right)
                .is_some_and(|part| part == &old[start..end])
        {
            for i in start..end {
                if !old[i].starts_with("option ") {
                    result[i] = Some(left + i - start);
                }
            }
        }
        start = end + 1;
    }
    result
}

struct List {
    target: String,
    positions: Vec<(String, Option<usize>)>,
}

#[derive(Default)]
pub(super) struct Migration(HashMap<Address, List>);

impl Migration {
    fn insert(&mut self, address: Address, list: List) -> Result<()> {
        if self.0.insert(address, list).is_some() {
            return Err(invalid());
        }
        Ok(())
    }

    pub(super) fn read(text: &str, from: &str, to: &str) -> Result<Self> {
        let json = decode(text)?;
        let data = json.get("data").ok_or_else(invalid)?;
        if !field(data, "from")?.eq_ignore_ascii_case(from) || field(data, "to")? != to {
            return Err(RuntimeError::snapshot(
                "Migration does not match the saved and loaded script fingerprints.",
            ));
        }
        let mut map = Self::default();
        for row in rows(&json)? {
            let (file, section, path, target, entries) = row?;
            let mut positions = Vec::with_capacity(entries.len());
            let mut seen = HashSet::new();
            for entry in entries {
                let Some([Json::String(kind), value]) = entry.as_array() else {
                    return Err(invalid());
                };
                let index = match value {
                    Json::Null => None,
                    Json::Number(n) => {
                        let i = n.parse::<u32>().map_err(|_| invalid())? as usize;
                        if !seen.insert(i) {
                            return Err(invalid());
                        }
                        Some(i)
                    }
                    _ => return Err(invalid()),
                };
                positions.push((kind.clone(), index));
            }
            map.insert(
                (file.into(), section.into(), path.into()),
                List {
                    target: target.into(),
                    positions,
                },
            )?;
        }
        Ok(map)
    }

    fn list(&self, file: &str, section: &str, path: &str) -> Option<&List> {
        self.0.get(&(file.into(), section.into(), path.into()))
    }

    fn node(&self, file: &str, section: &str, path: &str, kind: Option<&str>) -> Option<String> {
        let (parent, index) = path.rsplit_once('/')?;
        let list = self.list(file, section, parent)?;
        let (expected, index) = list
            .positions
            .get(super::snapshot_script::path_index(index)?)?;
        if kind.is_some_and(|value| value != expected) {
            return None;
        }
        Some(format!("{}/{}", list.target, (*index)?))
    }

    pub(super) fn resolve(
        &self,
        file: &str,
        section: &str,
        path: &str,
        kind: &str,
    ) -> Option<String> {
        if kind == "step list" {
            return Some(self.list(file, section, path)?.target.clone());
        }
        self.node(file, section, path, Some(kind))
    }

    pub(super) fn cursor(
        &self,
        file: &str,
        section: &str,
        path: &str,
        index: usize,
        previous: Option<&str>,
        next: Option<&str>,
    ) -> Option<usize> {
        let list = self.list(file, section, path)?;
        if list.positions.get(index).map(|(kind, _)| kind.as_str()) != next {
            return None;
        }
        if index == 0 {
            return previous.is_none().then_some(0);
        }
        let (kind, target) = list.positions.get(index - 1)?;
        if Some(kind.as_str()) != previous {
            return None;
        }
        (*target)?.checked_add(1)
    }
}
