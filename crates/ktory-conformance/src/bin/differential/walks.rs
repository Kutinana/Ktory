use ktory_core::{Script, ast::StepKind, dotnet};
use serde_json::{Value, json};
use std::collections::BTreeSet;

const MODES: [&str; 3] = ["askHost", "treatUnknownAsTrue", "treatUnknownAsFalse"];

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        // SplitMix64, seeded by the script ID and walk index.
        self.0 = self.0.wrapping_add(0x9e3779b97f4a7c15);
        let mut word = self.0;
        word = (word ^ (word >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
        word = (word ^ (word >> 27)).wrapping_mul(0x94d049bb133111eb);
        word ^ (word >> 31)
    }

    fn index(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }
}

struct Inputs<'a> {
    entries: Vec<&'a str>,
    sections: Vec<&'a str>,
    languages: Vec<&'a str>,
    variables: Vec<&'a str>,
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
        Self {
            entries,
            sections,
            languages: languages
                .into_iter()
                .filter(|language| !language.is_empty())
                .collect(),
            variables: variables.into_iter().collect(),
        }
    }

    fn language<'b>(&'b self, unknown: &'b str, random: &mut Random) -> Option<&'b str> {
        match random.index(self.languages.len() + 2) {
            0 => None,
            1 => Some(unknown),
            index => Some(self.languages[index - 2]),
        }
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

pub(super) fn plans(id: &str, script: &Script, variant: bool) -> Vec<Value> {
    let inputs = Inputs::collect(script);
    let unknown_language = absent_name("xx".into(), &inputs.languages);
    let unknown_section = absent_name("__missing_section__".into(), &inputs.sections);
    let seed = id.bytes().fold(0xcbf29ce484222325_u64, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100000001b3)
    });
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
            let mut steps = vec![json!({
                "op": "start", "entry": entry, "primaryLanguage": primary,
                "secondaryLanguage": secondary, "saveToken": "initial",
            })];
            for i in 1..length {
                let step = if i == restart {
                    json!({"op": "invalidateSession"})
                } else if i == restart + 1 || i == restart + 3 {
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
                } else if i == 1 && mode_index == 0 && !inputs.variables.is_empty() {
                    // Exercise invalid batches before advancing a possible initial host request.
                    bad_answers(&mut random)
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
    // 80% advance. The other operations include unfiltered choices and deliberately invalid inputs.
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
