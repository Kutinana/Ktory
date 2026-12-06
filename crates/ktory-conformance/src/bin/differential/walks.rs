use ktory_core::{
    Script,
    ast::{StepKind, TagValue},
    dotnet,
};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

const MODES: [&str; 3] = ["askHost", "treatUnknownAsTrue", "treatUnknownAsFalse"];

pub(super) struct Random(pub(super) u64);

impl Random {
    fn next(&mut self) -> u64 {
        // SplitMix64, seeded by the script ID and walk index.
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut word = self.0;
        word = (word ^ (word >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        word = (word ^ (word >> 27)).wrapping_mul(0x94d049bb133111eb);
        word ^ (word >> 31)
    }

    pub(super) fn index(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }
}

struct Inputs<'a> {
    entries: Vec<&'a str>,
    sections: Vec<&'a str>,
    languages: Vec<&'a str>,
    variables: Vec<&'a str>,
    clock_values: Vec<f64>,
    clock_sources: Vec<&'a str>,
}

impl<'a> Inputs<'a> {
    fn collect(script: &'a Script) -> Self {
        let entries: Vec<_> = script
            .blocks
            .iter()
            .filter(|block| !block.is_root)
            .map(|block| block.label.as_str())
            .collect();
        let sections = std::iter::once("root")
            .chain(entries.iter().copied())
            .collect();
        let mut languages = BTreeSet::new();
        languages.extend(script.default_lang.as_deref());
        for block in &script.blocks {
            let settings = &block.declared_languages;
            languages.extend(settings.default_language.as_deref());
            languages.extend(settings.primary_language.as_deref());
            languages.extend(settings.secondary_language.as_deref());
        }
        for step in &script.steps {
            if let StepKind::Text { text_variants, .. } = &step.kind {
                languages.extend(text_variants.iter().map(|(language, _)| language.as_str()));
            }
        }
        for item in &script.items {
            languages.extend(
                item.label_variants
                    .iter()
                    .map(|(language, _)| language.as_str()),
            );
        }
        for speaker in &script.speakers {
            languages.extend(
                speaker
                    .display_names
                    .iter()
                    .map(|(language, _)| language.as_str()),
            );
        }
        let variables: BTreeSet<_> = script
            .steps
            .iter()
            .filter_map(|step| step.guard_condition.as_deref())
            .chain(
                script
                    .items
                    .iter()
                    .filter_map(|item| item.guard_condition.as_deref()),
            )
            .filter_map(variable_name)
            .collect();
        let mut clock_values = Vec::new();
        let mut clock_sources = BTreeSet::new();
        for tag in &script.tags {
            if dotnet::eq_ci(&tag.name, "clock") {
                clock_values.push(0.0);
                for (name, value) in &tag.named_args {
                    if dotnet::eq_ci(name, "source")
                        && let TagValue::String(source) = value
                        && !source.is_empty()
                    {
                        clock_sources.insert(source.as_str());
                    }
                }
            } else if dotnet::eq_ci(&tag.name, "at") {
                for (name, value) in &tag.named_args {
                    if dotnet::eq_ci(name, "value")
                        && let Some(threshold) = value.number()
                    {
                        clock_values.extend([threshold - 0.125, threshold, threshold + 0.125]);
                    }
                }
            }
        }
        if !clock_values.is_empty() {
            clock_values.extend([0.0, 0.125, 0.5, 1024.0]);
            clock_values.sort_by(f64::total_cmp);
            clock_values.dedup();
        }
        Self {
            entries,
            sections,
            languages: languages
                .into_iter()
                .filter(|language| !language.is_empty())
                .collect(),
            variables: variables.into_iter().collect(),
            clock_values,
            clock_sources: clock_sources.into_iter().collect(),
        }
    }

    fn language<'b>(&'b self, unknown: &'b str, random: &mut Random) -> Option<&'b str> {
        match random.index(self.languages.len() + 2) {
            0 => None,
            1 => Some(unknown),
            index => Some(self.languages[index - 2]),
        }
    }

    fn clock_value(&self, random: &mut Random) -> f64 {
        self.clock_values[random.index(self.clock_values.len())]
    }

    fn clock_source(&self, random: &mut Random) -> &str {
        self.clock_sources
            .get(random.index(self.clock_sources.len().max(1)))
            .copied()
            .unwrap_or("unused")
    }

    fn clock_update(&self, batch: bool, random: &mut Random) -> Value {
        let mut step = json!({"op": "updateClocks", "delta": self.clock_value(random).max(0.0)});
        if batch {
            let mut positions = Map::new();
            for _ in 0..self.clock_sources.len().min(2) {
                let source = self.clock_source(random);
                let position = (random.index(4) != 0).then(|| self.clock_value(random));
                positions.insert(source.to_owned(), json!(position));
            }
            step["sourcePositions"] = Value::Object(positions);
        }
        step
    }

    fn clock_publish(&self, random: &mut Random) -> Value {
        json!({
            "op": "publishClockPosition",
            "source": self.clock_source(random),
            "position": self.clock_value(random),
        })
    }

    fn invalid_clock_batch(&self, random: &mut Random) -> Value {
        if random.index(3) == 0 {
            return json!({"op": "updateClocks", "delta": -0.5, "sourcePositions": {}});
        }
        // Put a valid sample before an overflowing one to detect partial writes.
        let source = self.clock_sources.last().copied().unwrap_or("unused");
        let mut step = json!({
            "op": "updateClocks", "delta": 0.5, "sourcePositions": {source: 0.25}
        });
        step["sourcePositions"][format!("{source}~invalid")] =
            serde_json::from_str("1e309").expect("valid overflowing JSON number");
        step
    }
}

fn variable_name(expression: &str) -> Option<&str> {
    // The local evaluator recognizes a name or "not " followed by a name.
    let name = if expression
        .get(..4)
        .is_some_and(|prefix| dotnet::eq_ci(prefix, "not "))
    {
        expression[4..].trim()
    } else {
        expression
    };
    (name.starts_with(|c: char| !c.is_ascii_digit())
        && name.chars().all(|c| dotnet::word(c) || c == '.')
        && !dotnet::eq_ci(name, "true")
        && !dotnet::eq_ci(name, "false"))
    .then_some(name)
}

fn absent_name(mut name: String, used: &[&str]) -> String {
    while used.iter().any(|value| dotnet::eq_ci(value, &name)) {
        name.push('x');
    }
    name
}

pub(super) fn script_seed(id: &str) -> u64 {
    id.bytes().fold(0xcbf29ce484222325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    })
}

pub(super) fn plans(id: &str, script: &Script, variant: bool) -> Vec<Value> {
    let inputs = Inputs::collect(script);
    let has_clocks = !inputs.clock_values.is_empty();
    let unknown_language = absent_name("xx".into(), &inputs.languages);
    let unknown_section = absent_name("__missing_section__".into(), &inputs.sections);
    let seed = script_seed(id);
    let seeds = if variant { 1 } else { 2 };
    // Size base walks by script length. Short variants still get all three modes.
    let length = if variant {
        12
    } else {
        (64 + script.steps.len() * 2).min(240)
    };
    let mut plans = Vec::new();
    for (mode_index, mode) in MODES.into_iter().enumerate() {
        for seed_index in 0..seeds {
            let index = mode_index * seeds + seed_index;
            let mut random = Random(seed ^ index as u64);
            let section = if inputs.entries.is_empty() {
                None
            } else {
                Some(inputs.entries[random.index(inputs.entries.len())])
            };
            let entry = if seed_index == 0 { None } else { section };
            let primary = inputs.language(&unknown_language, &mut random);
            let secondary = inputs.language(&unknown_language, &mut random);
            let mut variables = serde_json::Map::new();
            for &name in &inputs.variables {
                if random.index(3) == 0 {
                    variables.insert(name.to_owned(), json!(random.index(2) == 0));
                }
            }
            // Bound trace size for scripts whose variants introduce non-yielding loops.
            let config = json!({
                "conditionMode": mode, "entry": entry, "variables": variables,
                "primaryLanguage": primary, "secondaryLanguage": secondary,
                "instructionBudget": 128, "batchBudget": 512,
            });
            let restart = length * 2 / 3;
            let begins_with_bad_answers = mode_index == 0 && !inputs.variables.is_empty();
            let invalid_clock_batch =
                has_clocks.then_some(1 + usize::from(begins_with_bad_answers));
            let mut steps = vec![json!({
                "op": "start", "entry": entry, "primaryLanguage": primary,
                "secondaryLanguage": secondary, "saveToken": "initial",
            })];
            for i in 1..length {
                let step = if i == restart {
                    json!({"op": "invalidateSession"})
                } else if i == restart + 1 || (i == restart + 3 && !has_clocks) {
                    json!({"op": "step", "token": "initial"})
                } else if i == restart + 2 {
                    let entry = match seed_index {
                        0 => section,
                        _ if mode_index == 0 => Some(unknown_section.as_str()),
                        _ => None,
                    };
                    json!({
                        "op": "start", "entry": entry,
                        "primaryLanguage": inputs.language(&unknown_language, &mut random),
                        "secondaryLanguage": inputs.language(&unknown_language, &mut random),
                    })
                } else if i == restart + 3 {
                    let mut step = if mode_index == 0 {
                        inputs.clock_publish(&mut random)
                    } else {
                        inputs.clock_update(mode_index == 1, &mut random)
                    };
                    step["token"] = json!("initial");
                    step
                } else if i == 1 && begins_with_bad_answers {
                    // Exercise invalid batches before advancing a possible initial host request.
                    bad_answers(&mut random)
                } else if Some(i) == invalid_clock_batch {
                    inputs.invalid_clock_batch(&mut random)
                } else {
                    next_step(&inputs, &unknown_language, &unknown_section, &mut random)
                };
                steps.push(step);
            }
            plans.push(json!({"config": config, "steps": steps}));
        }
    }
    plans
}

fn next_step(
    inputs: &Inputs<'_>,
    unknown_language: &str,
    unknown_section: &str,
    random: &mut Random,
) -> Value {
    // At least two thirds advance. Also exercise unfiltered choices, invalid inputs and clocks.
    match random.index(60) {
        0 => json!({"op": "step"}),
        1 => json!({"op": "choice", "choiceIndex": random.next()}),
        2 => json!({"op": "step", "token": "initial"}),
        3 => json!({"op": "break"}),
        4 => {
            json!({"op": "setLanguage", "primaryLanguage": inputs.language(unknown_language, random)})
        }
        5 => {
            json!({"op": "setSecondaryLanguage", "secondaryLanguage": inputs.language(unknown_language, random)})
        }
        6 => json!({
            "op": "setLanguages", "primaryLanguage": inputs.language(unknown_language, random),
            "secondaryLanguage": inputs.language(unknown_language, random),
        }),
        kind @ (7 | 8) => {
            let index = random.index(inputs.sections.len() + 1);
            let section = inputs
                .sections
                .get(index)
                .copied()
                .unwrap_or(unknown_section);
            if kind == 7 {
                json!({
                    "op": "setSectionLanguages", "section": section,
                    "primaryLanguage": inputs.language(unknown_language, random).unwrap_or(unknown_language),
                    "secondaryLanguage": inputs.language(unknown_language, random),
                })
            } else {
                json!({"op": "clearSectionLanguages", "section": section})
            }
        }
        9 => {
            let index = random.index(inputs.variables.len().max(1));
            let name = inputs.variables.get(index).copied().unwrap_or("unused");
            json!({"op": "setVariable", "name": name, "value": random.index(2) == 0})
        }
        10 => bad_answers(random),
        11 => json!({"op": "releaseOutput"}),
        kind @ 12..=19 if !inputs.clock_values.is_empty() => {
            let mut step = if kind >= 18 {
                inputs.clock_publish(random)
            } else {
                inputs.clock_update(kind >= 15, random)
            };
            if random.index(4) == 0 {
                step["token"] = json!("initial");
            }
            step
        }
        _ => json!({"op": "advance", "r": random.next()}),
    }
}

fn bad_answers(random: &mut Random) -> Value {
    match random.index(3) {
        0 => json!({"op": "provideEvaluations", "answers": null}),
        1 => json!({"op": "provideEvaluations", "answerCase": "extra"}),
        _ => json!({"op": "provideEvaluations", "answerCase": "old"}),
    }
}

pub(super) fn presentation_plans(id: &str, script: &Script) -> Vec<Value> {
    let inputs = Inputs::collect(script);
    let unknown = absent_name("xx".into(), &inputs.languages);
    let durations: Vec<_> = script
        .tags
        .iter()
        .filter(|tag| {
            ["wait", "next", "duration", "skippable"]
                .iter()
                .any(|name| dotnet::eq_ci(&tag.name, name))
        })
        .filter_map(|tag| ktory_core::ast::get_ci(&tag.named_args, "seconds")?.number())
        .chain(
            script
                .auto_policies
                .iter()
                .map(|policy| policy.default_wait_seconds),
        )
        .filter(|value| value.is_finite() && *value >= 0.0)
        .collect();
    let mut deltas = vec![0.0, 0.125, 0.5, 0.875, 1.0, 1.125, 1024.0];
    for duration in durations {
        deltas.extend([(duration - 0.125).max(0.0), duration, duration + 0.125]);
    }
    deltas.sort_by(f64::total_cmp);
    deltas.dedup();

    let seed = script_seed(id);
    [("single", true), ("single", false), ("multi", true)]
        .into_iter().enumerate().map(|(index, (mode, auto_step))| {
            let multi = mode == "multi";
            let mut random = Random(seed ^ (0xd178b574ccaf3201 + index as u64));
            let config = json!({
                "conditionMode": MODES[index], "presentation": mode, "autoStep": auto_step,
                "autoAdvanceBudget": 1 + random.index(3),
                "instructionBudget": 128, "batchBudget": 512,
            });
            let delta = |random: &mut Random| deltas[random.index(deltas.len())];
            let setup = if multi { "preparePresentation" } else { "setupPresentation" };
            let mut steps = vec![
                json!({"op": "notifyPrintingFinished"}),
                json!({"op": "start", "saveToken": "initial"}),
                json!({"op": setup}),
                json!({"op": "showDisplay"}),
                json!({"op": "finishDisplayPrinting"}),
                json!({"op": "setLanguages", "primaryLanguage": inputs.language(&unknown, &mut random),
                                             "secondaryLanguage": inputs.language(&unknown, &mut random)}),
                json!({"op": "refreshPresentationLanguage", "completePrinting": false}),
                json!({"op": "update", "delta": 0.0}),
                json!({"op": "notifyPrintingFinished"}),
            ];

            for round in 0..4 {
                let story_input = if !inputs.clock_values.is_empty() && round == 1 {
                    inputs.clock_publish(&mut random)
                } else {
                    json!({"op": "advance", "r": random.next()})
                };
                let delta = delta(&mut random);
                let language = inputs.language(&unknown, &mut random);
                let language_step = if round % 2 == 0 {
                    json!({"op": "setLanguage", "primaryLanguage": language})
                } else {
                    json!({"op": "setSecondaryLanguage", "secondaryLanguage": language})
                };
                steps.extend([
                    json!({"op": "update", "delta": delta}),
                    json!({"op": "updateDisplay", "delta": delta}),
                    json!({"op": if multi || round % 2 == 0 { "handleUserClick" } else { "requestAdvance" }}),
                    story_input,
                    json!({"op": if round % 2 == 0 { setup } else { "setupPresentation" }}),
                    json!({"op": "showDisplay"}),
                    json!({"op": "finishDisplayPrinting", "token": "initial"}),
                    json!({"op": "finishDisplayPrinting"}),
                    language_step,
                    json!({"op": "refreshPresentationLanguage", "secondaryOnly": round % 2 != 0, "completePrinting": round < 2}),
                    json!({"op": "update", "delta": delta, "token": if round % 2 == 0 { "current" } else { "initial" }}),
                    json!({"op": "handleUserClick"}),
                    json!({"op": "notifyPrintingFinished"}),
                ]);
                if round == 1 {
                    steps.extend([
                        json!({"op": "invalidateSession"}),
                        json!({"op": "updateDisplay", "delta": 1024.0}),
                        json!({"op": "start", "entry": inputs.entries.get(random.index(inputs.entries.len().max(1)))}),
                        json!({"op": "notifyPrintingFinished", "token": "initial"}),
                        json!({"op": "clearDisplay"}),
                        json!({"op": "setupPresentation"}),
                        json!({"op": "showDisplay"}),
                    ]);
                }
            }
            steps.extend([
                json!({"op": "update", "delta": -0.5}),
                json!({"op": "updateDisplay", "delta": -0.5}),
                json!({"op": "clearDisplay"}),
            ]);
            json!({"config": config, "steps": steps})
        }).collect()
}
