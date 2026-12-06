use ktory_conformance::{
    RuntimeWalk, canonical_json, case_paths, compare, diagnostics, ordinal_cmp, read_case,
    read_repo_file, read_text, repository_root,
};
use ktory_core::{Script, SyntaxError, TagDeclarations, json::Json, lint, parse};
use serde_json::{Value, json, value::RawValue};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    io::BufWriter,
    path::Path,
    process::{Command, ExitCode},
};

#[path = "differential/oracle.rs"]
mod oracle;
#[path = "differential/walks.rs"]
mod walks;

struct Declaration {
    id: String,
    json: String,
    file: bool,
}

struct ScriptInput {
    id: String,
    source: String,
    variant: bool,
    declarations: BTreeSet<String>,
}

#[derive(Default)]
struct Corpus {
    declarations: Vec<Declaration>,
    scripts: Vec<ScriptInput>,
}

impl Corpus {
    fn dump(&self, prepared: &[PreparedScript]) -> Value {
        json!({
            "declarations":self.declarations.iter().map(|d|json!({"id":d.id,"json":d.json,"file":d.file})).collect::<Vec<_>>(),
            "scripts":self.scripts.iter().zip(prepared).map(|(s, p)|json!({"id":s.id,"source":s.source,"declarations":s.declarations,"walks":p.walks})).collect::<Vec<_>>(),
        })
    }
}

struct PreparedScript {
    parsed: Result<Script, SyntaxError>,
    walks: Vec<Value>,
    presentation_walks: Vec<Value>,
}

impl PreparedScript {
    fn new(input: &ScriptInput) -> Self {
        let parsed = parse(&input.source);
        let walks = parsed.as_ref().map_or_else(
            |_| Vec::new(),
            |script| walks::plans(&input.id, script, input.variant),
        );
        let presentation_walks = match &parsed {
            Ok(script) if !input.variant => walks::presentation_plans(&input.id, script),
            _ => Vec::new(),
        };
        Self {
            parsed,
            walks,
            presentation_walks,
        }
    }
}

fn tracked_files(root: &Path) -> Result<Vec<String>, String> {
    let output = Command::new("git")
        .args(["ls-files", "-z", "--", "*.ktr", "*.tags.json"])
        .current_dir(root)
        .output()
        .map_err(|e| format!("Could not run git ls-files: {e}"))?;
    if !output.status.success() {
        return Err(format!(
            "git ls-files failed: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }
    let text = String::from_utf8(output.stdout).map_err(|e| e.to_string())?;
    let mut paths: Vec<_> = text
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(str::to_owned)
        .collect();
    paths.sort_by(|a, b| ordinal_cmp(a, b));
    Ok(paths)
}

struct FixtureInputs {
    scripts: Vec<(String, String)>,
    script_files: BTreeSet<String>,
    declarations: Vec<(String, String)>,
    declaration_files: BTreeSet<String>,
}

fn fixture_inputs(value: &Value) -> FixtureInputs {
    fn visit(value: &Value, path: &str, found: &mut FixtureInputs) {
        match value {
            Value::Object(fields) => {
                let mut fields: Vec<_> = fields.iter().collect();
                fields.sort_by(|(a, _), (b, _)| ordinal_cmp(a, b));
                for (key, value) in fields {
                    let child = format!("{path}.{key}");
                    match (key.as_str(), value) {
                        ("script", Value::String(source)) => {
                            found.scripts.push((child.clone(), source.clone()))
                        }
                        ("scriptFile", Value::String(file)) => {
                            found.script_files.insert(file.clone());
                        }
                        ("tagDeclarations", Value::Object(_)) => found
                            .declarations
                            .push((child.clone(), canonical_json(value))),
                        ("tagDeclarations", Value::String(file)) => {
                            found.declaration_files.insert(file.clone());
                        }
                        _ => {}
                    }
                    visit(value, &child, found);
                }
            }
            Value::Array(items) => {
                for (i, item) in items.iter().enumerate() {
                    visit(item, &format!("{path}[{i}]"), found);
                }
            }
            _ => {}
        }
    }
    let mut found = FixtureInputs {
        scripts: Vec::new(),
        script_files: BTreeSet::new(),
        declarations: Vec::new(),
        declaration_files: BTreeSet::new(),
    };
    visit(value, "$", &mut found);
    found
}

fn variants(base: ScriptInput, dest: &mut Vec<ScriptInput>) {
    // Keep physical line boundaries (including lone CR), and preserve the
    // exact separators between retained lines. A terminal newline creates an
    // empty final line, as in the parser.
    let source = &base.source;
    let bytes = source.as_bytes();
    let mut lines = Vec::new();
    let (mut start, mut i) = (0, 0);
    while i < bytes.len() {
        if matches!(bytes[i], b'\r' | b'\n') {
            lines.push((start, i));
            i += if bytes[i] == b'\r' && bytes.get(i + 1) == Some(&b'\n') {
                2
            } else {
                1
            };
            start = i;
        } else {
            i += 1;
        }
    }
    lines.push((start, bytes.len()));
    let new_variant = |suffix: String, source: String| ScriptInput {
        id: format!("{}:{suffix}", base.id),
        source,
        variant: true,
        declarations: base.declarations.clone(),
    };
    dest.push(new_variant("prefix:0".into(), String::new()));
    for (i, &(_, end)) in lines.iter().enumerate() {
        dest.push(new_variant(
            format!("prefix:{}", i + 1),
            source[..end].to_owned(),
        ));
    }
    for (i, &(start, _)) in lines.iter().enumerate() {
        let remaining = if let Some(&(next_start, _)) = lines.get(i + 1) {
            format!("{}{}", &source[..start], &source[next_start..])
        } else if i > 0 {
            source[..lines[i - 1].1].to_owned()
        } else {
            String::new()
        };
        dest.push(new_variant(format!("delete:{}", i + 1), remaining));
    }
    dest.push(base);
}

fn build_corpus(root: &Path) -> Result<Corpus, String> {
    let mut corpus = Corpus::default();
    let files = tracked_files(root)?;
    let mut scripts = Vec::new();
    let declaration_files: BTreeSet<_> = files
        .iter()
        .filter(|p| p.ends_with(".tags.json"))
        .cloned()
        .collect();
    for file in &declaration_files {
        corpus.declarations.push(Declaration {
            id: file.clone(),
            json: read_text(&root.join(file))?,
            file: true,
        });
    }
    // All tracked scripts are bundled in the source repository. Test them with
    // every declarations file, including the file in their own directory.
    let mut file_associations: BTreeMap<String, BTreeSet<String>> = files
        .iter()
        .filter(|p| p.ends_with(".ktr"))
        .map(|p| (p.clone(), declaration_files.clone()))
        .collect();
    for path in case_paths(root)? {
        let fixture = read_case(root, &path)?;
        let found = fixture_inputs(&fixture);
        let mut declarations = BTreeSet::new();
        for (location, text) in found.declarations {
            let id = format!("case:{path}:{location}");
            declarations.insert(id.clone());
            corpus.declarations.push(Declaration {
                id,
                json: text,
                file: false,
            });
        }
        for file in found.declaration_files {
            // Validate even if the file is already present in the tracked set.
            let text = read_repo_file(root, &file, ".json")?;
            declarations.insert(file.clone());
            if !corpus.declarations.iter().any(|d| d.id == file) {
                corpus.declarations.push(Declaration {
                    id: file,
                    json: text,
                    file: true,
                });
            }
        }
        for (location, source) in found.scripts {
            scripts.push(ScriptInput {
                id: format!("case:{path}:{location}"),
                source,
                variant: false,
                declarations: declarations.clone(),
            });
        }
        for file in found.script_files {
            read_repo_file(root, &file, ".ktr")?;
            file_associations
                .entry(file)
                .or_default()
                .extend(declarations.iter().cloned());
        }
    }
    for (file, declarations) in file_associations {
        scripts.push(ScriptInput {
            id: file.clone(),
            source: read_text(&root.join(file))?,
            variant: false,
            declarations,
        });
    }
    corpus
        .declarations
        .sort_by(|a, b| ordinal_cmp(&a.id, &b.id));
    for script in scripts {
        variants(script, &mut corpus.scripts);
    }
    corpus.scripts.sort_by(|a, b| ordinal_cmp(&a.id, &b.id));
    if corpus.scripts.is_empty() || corpus.declarations.is_empty() {
        return Err("Differential corpus is empty.".into());
    }
    Ok(corpus)
}

fn core_json(value: Json) -> Value {
    serde_json::from_str(&value.stringify()).expect("valid core JSON")
}

fn script_result(
    script: &ScriptInput,
    prepared: &PreparedScript,
    parsed: &BTreeMap<&str, ktory_core::TagDeclarationParseResult>,
) -> Value {
    let parsed_script = match &prepared.parsed {
        Ok(value) => json!({"ast":core_json(value.dump_json()),"error":null}),
        Err(error) => {
            json!({"ast":null,"error":{"message":error.message,"line":error.line,"column":error.column}})
        }
    };
    let with_declarations: Vec<_> = script.declarations.iter().filter_map(|id| {
        let declarations = parsed[id.as_str()].declarations.as_ref()?;
        Some(json!({"id":id,"diagnostics":diagnostics(&lint(&script.source,Some(declarations)),false)}))
    }).collect();
    json!({"id":script.id,"parse":parsed_script,"lint":diagnostics(&lint(&script.source,None),false),"withDeclarations":with_declarations})
}

#[derive(Default)]
struct Comparison {
    inputs: usize,
    fields: usize,
    differences: usize,
}

impl Comparison {
    fn check(
        &mut self,
        expected: &Value,
        actual: &Value,
        reported: &mut usize,
        context: impl FnOnce() -> String,
    ) {
        self.inputs += 1;
        if let Some(difference) = compare(expected, actual, "$", &mut self.fields) {
            self.differences += 1;
            if *reported < 50 {
                *reported += 1;
                println!("{}: {difference}", context());
            }
        }
    }
}

#[derive(Default)]
struct WalkCounts {
    scripts: usize,
    walks: usize,
    comparison: Comparison,
}

impl WalkCounts {
    fn check(
        &mut self,
        id: &str,
        script: &Script,
        plans: &[Value],
        mut expected: Value,
        reported: &mut usize,
    ) -> Result<(), String> {
        let results = expected
            .as_array_mut()
            .ok_or_else(|| format!("{id}: missing walk results"))?;
        if results.len() != plans.len() {
            return Err(format!(
                "{id}: got {} walk results for {} plans",
                results.len(),
                plans.len()
            ));
        }
        self.scripts += 1;
        for (walk, (plan, result)) in plans.iter().zip(results).enumerate() {
            self.walks += 1;
            let steps = plan["steps"].as_array().expect("generated steps");
            let outputs = result
                .as_array_mut()
                .filter(|outputs| outputs.len() == steps.len())
                .ok_or_else(|| format!("{id}, walk {walk}: expected {} op results", steps.len()))?;
            let mut runner = RuntimeWalk::new(script.clone(), &plan["config"])
                .map_err(|error| format!("{id}, walk {walk}: {error}"))?;
            for (index, (step, output)) in steps.iter().zip(outputs).enumerate() {
                let context = || format!("{id}, walk {walk}, op {index} {step}");
                let actual = runner
                    .run(step)
                    .map_err(|error| format!("{}: {error}", context()))?;
                if plan["config"]["presentation"].is_null() {
                    // The original C# runner omits the unused presentation result.
                    output
                        .as_object_mut()
                        .ok_or_else(|| {
                            format!("{}: expected a C# walk observation object", context())
                        })?
                        .entry("presentation")
                        .or_insert(Value::Null);
                }
                self.comparison.check(output, &actual, reported, context);
            }
        }
        Ok(())
    }

    fn print(&self, name: &str) {
        let Comparison {
            inputs: ops,
            fields,
            differences,
        } = self.comparison;
        println!(
            "{name}: {} scripts walked, {} walks, {ops} ops compared, {fields} compared fields, {differences} differences",
            self.scripts, self.walks,
        );
    }
}

fn run() -> Result<bool, String> {
    let root = repository_root();
    let corpus = build_corpus(&root)?;
    let prepared: Vec<_> = corpus.scripts.iter().map(PreparedScript::new).collect();
    let directory = root.join("target/differential");
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let corpus_path = directory.join("corpus.json");
    let output_path = directory.join("csharp-results.json");
    {
        // Close the file before dotnet opens it: Windows refuses to share it.
        let mut corpus_file =
            BufWriter::new(fs::File::create(&corpus_path).map_err(|e| e.to_string())?);
        serde_json::to_writer(&mut corpus_file, &corpus.dump(&prepared))
            .map_err(|e| e.to_string())?;
        std::io::Write::flush(&mut corpus_file).map_err(|e| e.to_string())?;
    }
    println!(
        "Corpus: {} scripts (including variants), {} declaration inputs",
        corpus.scripts.len(),
        corpus.declarations.len()
    );
    let status = Command::new("dotnet")
        .args([
            "run",
            "--project",
            "tests/Ktory.Differential",
            "-c",
            "Release",
            "--",
        ])
        .arg(&corpus_path)
        .arg(&output_path)
        .current_dir(&root)
        .status()
        .map_err(|e| format!("Failed to start dotnet: {e}"))?;
    if !status.success() {
        return Err(format!("C# differential runner exited with {status}"));
    }

    // Borrow script results from the file and only expand one script at a time.
    let output = fs::read(&output_path).map_err(|e| e.to_string())?;
    let expected: BTreeMap<String, &RawValue> =
        serde_json::from_slice(&output).map_err(|e| e.to_string())?;
    let read = |key| {
        expected
            .get(key)
            .map(|value| value.get())
            .ok_or_else(|| format!("Missing C# output '{key}'"))
    };
    let parsed: BTreeMap<_, _> = corpus
        .declarations
        .iter()
        .map(|d| (d.id.as_str(), TagDeclarations::parse(&d.json)))
        .collect();
    let mut static_comparison = Comparison::default();
    let mut reported = 0;
    let expected_decl: Vec<Value> =
        serde_json::from_str(read("declarations")?).map_err(|e| e.to_string())?;
    if expected_decl.len() != corpus.declarations.len() {
        return Err(format!(
            "C# output has {} declarations, expected {}",
            expected_decl.len(),
            corpus.declarations.len()
        ));
    }
    for (d, expected) in corpus.declarations.iter().zip(&expected_decl) {
        static_comparison.check(
            expected,
            &json!({"id":d.id,"result":core_json(parsed[d.id.as_str()].dump_json())}),
            &mut reported,
            || d.id.clone(),
        );
    }
    let files: Vec<_> = corpus
        .declarations
        .iter()
        .filter(|d| d.file)
        .map(|d| (d.id.clone(), d.json.clone()))
        .collect();
    static_comparison.check(
        &serde_json::from_str(read("merge")?).map_err(|e| e.to_string())?,
        &core_json(TagDeclarations::merge(&files).dump_json()),
        &mut reported,
        || "merge".into(),
    );
    let expected_scripts: Vec<&RawValue> =
        serde_json::from_str(read("scripts")?).map_err(|e| e.to_string())?;
    if expected_scripts.len() != corpus.scripts.len() {
        return Err(format!(
            "C# output has {} scripts, expected {}",
            expected_scripts.len(),
            corpus.scripts.len()
        ));
    }
    let mut walks = WalkCounts::default();
    for ((script, prepared), expected) in corpus.scripts.iter().zip(&prepared).zip(expected_scripts)
    {
        let mut expected: Value =
            serde_json::from_str(expected.get()).map_err(|e| e.to_string())?;
        let results = expected
            .as_object_mut()
            .and_then(|object| object.remove("walks"))
            .ok_or_else(|| format!("{}: missing C# walks", script.id))?;
        static_comparison.check(
            &expected,
            &script_result(script, prepared, &parsed),
            &mut reported,
            || script.id.clone(),
        );
        if let Ok(ast) = &prepared.parsed
            && expected["parse"]["error"].is_null()
        {
            walks.check(&script.id, ast, &prepared.walks, results, &mut reported)?;
        }
    }
    let Comparison {
        inputs,
        fields,
        differences,
    } = static_comparison;
    println!("Differential: {inputs} inputs, {fields} compared fields, {differences} differences");
    walks.print("Runtime walks");
    drop(expected);
    drop(output);

    let presentation_scripts: Vec<_> = corpus
        .scripts
        .iter()
        .zip(&prepared)
        .filter(|(_, prepared)| !prepared.presentation_walks.is_empty())
        .collect();
    let presentation_input = json!(
        presentation_scripts
            .iter()
            .map(|(script, prepared)| json!({
                "id": script.id,
                "source": script.source,
                "walks": prepared.presentation_walks,
            }))
            .collect::<Vec<_>>()
    );
    let presentation_path = oracle::run(&root, &directory, &presentation_input)?;
    let output = fs::read(&presentation_path).map_err(|e| e.to_string())?;
    let mut expected: BTreeMap<String, &RawValue> =
        serde_json::from_slice(&output).map_err(|e| e.to_string())?;
    let mut presentation_walks = WalkCounts::default();
    for (script, prepared) in presentation_scripts {
        let results = expected
            .remove(&script.id)
            .ok_or_else(|| format!("{}: missing C# presentation walks", script.id))?;
        let results = serde_json::from_str(results.get()).map_err(|e| e.to_string())?;
        presentation_walks.check(
            &script.id,
            prepared
                .parsed
                .as_ref()
                .expect("parsed presentation script"),
            &prepared.presentation_walks,
            results,
            &mut reported,
        )?;
    }
    if !expected.is_empty() {
        return Err("Unexpected C# presentation walks.".into());
    }
    presentation_walks.print("Presentation walks");
    let runtime_bytes = fs::metadata(output_path).map_err(|e| e.to_string())?.len();
    let presentation_bytes = output.len() as u64;
    println!(
        "C# results: {} bytes ({runtime_bytes} runtime + {presentation_bytes} presentation)",
        runtime_bytes + presentation_bytes
    );
    Ok(differences == 0
        && walks.comparison.differences == 0
        && presentation_walks.comparison.differences == 0)
}

fn main() -> ExitCode {
    match run() {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variants_preserve_source_line_endings() {
        let mut generated = Vec::new();
        variants(
            ScriptInput {
                id: "test".into(),
                source: "a\r\nb\rc\n".into(),
                variant: false,
                declarations: BTreeSet::new(),
            },
            &mut generated,
        );
        assert_eq!(generated[0].source, "");
        assert_eq!(generated[1].source, "a");
        assert_eq!(generated[2].source, "a\r\nb");
        assert_eq!(generated[3].source, "a\r\nb\rc");
        assert_eq!(generated[4].source, "a\r\nb\rc\n");
        assert_eq!(generated[5].source, "b\rc\n");
        assert_eq!(generated[6].source, "a\r\nc\n");
        assert_eq!(generated[7].source, "a\r\nb\r");
        assert_eq!(generated[8].source, "a\r\nb\rc");
        assert_eq!(generated.last().unwrap().source, "a\r\nb\rc\n");
    }
}
