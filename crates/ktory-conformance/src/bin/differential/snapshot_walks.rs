use super::{PreparedScript, ScriptInput, walks};
use ktory_conformance::RuntimeWalk;
use ktory_core::{Script, ast::StepKind, parse};
use serde_json::{Value, json};
use std::{borrow::Cow, collections::BTreeMap};

pub(super) fn add_to_plans(
    scripts: &[ScriptInput],
    prepared: &mut [PreparedScript],
) -> Result<(), String> {
    let mut variants = BTreeMap::<&str, Vec<&str>>::new();
    for (input, prepared) in scripts.iter().zip(prepared.iter()) {
        if input.variant
            && prepared.parsed.is_ok()
            && let Some((base, _)) = input
                .id
                .rsplit_once(':')
                .and_then(|(id, _)| id.rsplit_once(':'))
        {
            variants.entry(base).or_default().push(&input.source);
        }
    }

    for (input, prepared) in scripts.iter().zip(prepared) {
        let Ok(script) = &prepared.parsed else {
            continue;
        };
        let seed = walks::script_seed(&input.id);
        let story_count = prepared.walks.len();
        let all_plans = prepared
            .walks
            .iter_mut()
            .chain(&mut prepared.presentation_walks);
        for (index, plan) in all_plans.enumerate() {
            let random = seed.wrapping_add(index as u64);
            add_checkpoints(plan, random);
            let bad_inputs = index == 0 && input.id == "case:snapshot/beat-roundtrip.json:$.script";
            let cross = (index == 0 && (seed.is_multiple_of(8) || bad_inputs))
                || (index == story_count && seed.is_multiple_of(11));
            if cross {
                preload_external_snapshots(script, plan, bad_inputs)?;
            }
            if bad_inputs {
                add_boundary_probes(plan, &input.source);
            }
            if !input.variant
                && index == (seed as usize % 2)
                && let Some(edit) = edited_source(
                    input,
                    script,
                    variants.get(input.id.as_str()).map(Vec::as_slice),
                    seed,
                )
            {
                let steps = plan["steps"].as_array_mut().expect("walk steps");
                steps.extend([
                    json!({"op": "start"}),
                    export("beforeEdit"),
                    json!({"op": "loadScript", "script": edit}),
                    json!({"op": "restoreSnapshot", "name": "beforeEdit", "snapshotCase": "edited"}),
                    json!({"op": "advance", "r": random}),
                    export("afterEdit"),
                ]);
            }
        }
    }
    Ok(())
}

fn export(name: &str) -> Value {
    json!({"op": "exportSnapshot", "name": name})
}

fn add_checkpoints(plan: &mut Value, seed: u64) {
    let presentation = !plan["config"]["presentation"].is_null();
    let steps = plan["steps"].as_array_mut().expect("walk steps");
    let mut random = walks::Random(seed);
    let early = if presentation { 2 } else { 1 };
    steps.insert(early, export("early"));
    let later = early + 1 + random.index(steps.len() / 4);
    steps.insert(later, export("later"));
    let midway = steps.len() / 2 + random.index(steps.len() / 8);
    steps.insert(
        midway,
        json!({"op": "restoreSnapshot", "name": "later", "fallback": "early", "snapshotCase": "local"}),
    );
}

fn edited_source(
    input: &ScriptInput,
    script: &Script,
    variants: Option<&[&str]>,
    seed: u64,
) -> Option<String> {
    let variant = variants
        .into_iter()
        .flatten()
        .copied()
        .filter(|&source| source != input.source)
        .collect::<Vec<_>>();
    let pick_variant = || {
        variant
            .get(seed as usize % variant.len().max(1))
            .map(|&s| s.to_owned())
    };
    if seed.is_multiple_of(2)
        && let Some(edit) = pick_variant()
    {
        return Some(edit);
    }

    // Keep the text node and its path while changing its contents.
    if let Some(first_text) = script
        .steps
        .iter()
        .find(|step| matches!(step.kind, StepKind::Text { .. }))
    {
        let normalized = input.source.replace("\r\n", "\n").replace('\r', "\n");
        let line = (first_text.line_number - 1) as usize;
        let mut lines: Vec<_> = normalized.split('\n').map(str::to_owned).collect();
        if let Some(text) = lines.get_mut(line) {
            text.push_str(" edited");
            let edit = lines.join("\n");
            if parse(&edit).is_ok() {
                return Some(edit);
            }
        }
    }
    pick_variant()
}

fn preload_external_snapshots(
    script: &Script,
    plan: &mut Value,
    bad_inputs: bool,
) -> Result<(), String> {
    // Give C# the Rust export from the matching prefix before launching the oracle.
    let config = plan["config"].clone();
    let steps = plan["steps"].as_array_mut().expect("walk steps");
    let mut runner = RuntimeWalk::new(script.clone(), &config)?;
    for step in steps.iter_mut() {
        if step["op"] == "restoreSnapshot" {
            if let Some(name) = saved_name(step, &runner) {
                let raw = runner.snapshot(name).expect("saved snapshot");
                step["name"] = json!(name);
                step["snapshotCase"] = json!("cross");
                step["snapshotJson"] = json!(raw);
            }
            break;
        }
        runner.run(step)?;
    }
    if bad_inputs {
        let raw = runner
            .snapshot("early")
            .ok_or("Missing corruption source snapshot")?;
        steps.push(json!({"op": "start"}));
        steps.push(export("beforeBadInputs"));
        steps.extend(corrupted(raw)?);
        steps.push(export("afterBadInputs"));
    }
    Ok(())
}

fn add_boundary_probes(plan: &mut Value, source: &str) {
    let steps = plan["steps"].as_array_mut().expect("walk steps");
    steps.extend([
        json!({"op": "start"}),
        json!({"op": "releaseOutput"}),
        export("released"),
        json!({"op": "step"}),
        json!({"op": "restoreSnapshot", "name": "released", "snapshotCase": "local"}),
        export("afterReleaseRestore"),
        json!({"op": "step"}),
        export("atEnd"),
        json!({"op": "loadScript", "script": format!("{source}\n: appended")}),
        json!({"op": "restoreSnapshot", "name": "atEnd", "snapshotCase": "edited"}),
        json!({"op": "step"}),
        export("afterAppend"),
    ]);
}

fn corrupted(raw: &str) -> Result<Vec<Value>, String> {
    let data: Value = serde_json::from_str(raw).map_err(|error| error.to_string())?;
    let mut wrong_version = data.clone();
    wrong_version["version"] = json!(99);
    let mut missing = data.clone();
    missing
        .as_object_mut()
        .expect("snapshot object")
        .remove("releasedMain");
    let mut wrong_type = data.clone();
    wrong_type["elapsedSeconds"] = json!(false);
    let mut out_of_range = data;
    out_of_range["lanes"][0]["cursor"]["index"] = json!(i64::MAX);
    let examples = [
        raw.strip_suffix('}').unwrap_or(raw).to_owned(),
        wrong_version.to_string(),
        missing.to_string(),
        wrong_type.to_string(),
        out_of_range.to_string(),
        " \r\n\t".to_owned(),
        "{\r\n\"😀\": }".to_owned(),
        r#"{"version":1,"version":1}"#.to_owned(),
    ];
    Ok(examples
        .into_iter()
        .map(|snapshot| {
            json!({
                "op": "restoreSnapshot", "snapshotJson": snapshot, "snapshotCase": "bad",
            })
        })
        .collect())
}

fn saved_name<'a>(step: &'a Value, runner: &RuntimeWalk<'_>) -> Option<&'a str> {
    ["name", "fallback"].into_iter().find_map(|field| {
        step[field]
            .as_str()
            .filter(|name| runner.snapshot(name).is_some())
    })
}

#[derive(Default)]
pub(super) struct SnapshotCounts {
    pub export_attempts: usize,
    pub exports_compared: usize,
    pub local: usize,
    pub cross: usize,
    pub edited: usize,
    pub bad: usize,
    pub edited_success: usize,
    pub edited_rejected: usize,
}

impl SnapshotCounts {
    pub fn print(&self) {
        println!(
            "Snapshots: {}/{} exports compared byte for byte, {} restores, {} cross restores (each direction), {} edited-script restores ({} succeeded, {} rejected), {} bad inputs",
            self.exports_compared,
            self.export_attempts,
            self.local + self.cross + self.edited + self.bad,
            self.cross,
            self.edited,
            self.edited_success,
            self.edited_rejected,
            self.bad,
        );
    }
}

pub(super) fn resolve<'a>(
    step: &'a Value,
    runner: &RuntimeWalk<'_>,
    reference: &BTreeMap<&str, String>,
) -> Cow<'a, Value> {
    if step["op"] != "restoreSnapshot" {
        return Cow::Borrowed(step);
    }
    let name = step["name"].as_str().unwrap_or_default();
    if step["snapshotCase"] == "cross" {
        if let Some(raw) = reference.get(name) {
            let mut resolved = step.clone();
            resolved["snapshotJson"] = json!(raw);
            return Cow::Owned(resolved);
        }
    } else if step["snapshotJson"].is_string() {
        return Cow::Borrowed(step);
    } else if let Some(saved) = saved_name(step, runner) {
        if saved == name {
            return Cow::Borrowed(step);
        }
        let mut resolved = step.clone();
        resolved["name"] = json!(saved);
        return Cow::Owned(resolved);
    }
    // A non-settled export records its error, so there is no saved state to restore.
    Cow::Owned(json!({"op": "updateDisplay", "delta": 0.0}))
}

pub(super) fn raw_difference(reference: Option<&str>, rust: Option<&str>) -> Option<String> {
    if reference == rust {
        return None;
    }
    Some(match (reference, rust) {
        (Some(reference), Some(rust)) => {
            let index = reference
                .bytes()
                .zip(rust.bytes())
                .position(|(a, b)| a != b)
                .unwrap_or(reference.len().min(rust.len()));
            let reference_byte = reference.as_bytes().get(index);
            let rust_byte = rust.as_bytes().get(index);
            format!(
                "$.rawSnapshot: first different byte at offset {index} (C# {reference_byte:02x?}, Rust {rust_byte:02x?}); lengths {} and {}",
                reference.len(),
                rust.len(),
            )
        }
        _ => format!(
            "$.rawSnapshot: export present in C# {}, in Rust {}",
            reference.is_some(),
            rust.is_some(),
        ),
    })
}

impl SnapshotCounts {
    pub fn restored(&mut self, step: &Value, observation: &Value) {
        match step["snapshotCase"].as_str() {
            Some("cross") => self.cross += 1,
            Some("edited") => {
                self.edited += 1;
                if observation["error"].is_null() {
                    self.edited_success += 1;
                } else {
                    self.edited_rejected += 1;
                }
            }
            Some("bad") => self.bad += 1,
            Some("local") => self.local += 1,
            _ => {}
        }
    }

    pub fn merge(self, other: Self) -> Self {
        Self {
            export_attempts: self.export_attempts + other.export_attempts,
            exports_compared: self.exports_compared + other.exports_compared,
            local: self.local + other.local,
            cross: self.cross + other.cross,
            edited: self.edited + other.edited,
            bad: self.bad + other.bad,
            edited_success: self.edited_success + other.edited_success,
            edited_rejected: self.edited_rejected + other.edited_rejected,
        }
    }
}
