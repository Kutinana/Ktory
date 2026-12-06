use ktory_conformance::{
    canonical_json, case_paths, compare, diagnostics, ordinal_cmp, read_case, read_repo_file,
    read_text, repository_root,
};
use ktory_core::{TagDeclarations, json::Json, lint, parse};
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    process::{Command, ExitCode},
};

struct Declaration {
    id: String,
    json: String,
    file: bool,
}

struct ScriptInput {
    id: String,
    source: String,
    declarations: BTreeSet<String>,
}

#[derive(Default)]
struct Corpus {
    declarations: Vec<Declaration>,
    scripts: Vec<ScriptInput>,
}

impl Corpus {
    fn dump(&self) -> Value {
        json!({
            "declarations":self.declarations.iter().map(|d|json!({"id":d.id,"json":d.json,"file":d.file})).collect::<Vec<_>>(),
            "scripts":self.scripts.iter().map(|s|json!({"id":s.id,"source":s.source,"declarations":s.declarations})).collect::<Vec<_>>(),
        })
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
    parsed: &BTreeMap<&str, ktory_core::TagDeclarationParseResult>,
) -> Value {
    let parsed_script = match parse(&script.source) {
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

fn run() -> Result<bool, String> {
    let root = repository_root();
    let corpus = build_corpus(&root)?;
    let directory = root.join("target/differential");
    fs::create_dir_all(&directory).map_err(|e| e.to_string())?;
    let corpus_path = directory.join("corpus.json");
    let output_path = directory.join("csharp-results.json");
    fs::write(
        &corpus_path,
        serde_json::to_vec(&corpus.dump()).map_err(|e| e.to_string())?,
    )
    .map_err(|e| e.to_string())?;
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

    let expected: Value =
        serde_json::from_slice(&fs::read(&output_path).map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
    let parsed: BTreeMap<_, _> = corpus
        .declarations
        .iter()
        .map(|d| (d.id.as_str(), TagDeclarations::parse(&d.json)))
        .collect();
    let mut differences = 0;
    let mut fields = 0;
    let mut inputs = 0;
    let mut check = |id: &str, expected: &Value, actual: Value| {
        inputs += 1;
        if let Some(difference) = compare(expected, &actual, "$", &mut fields) {
            differences += 1;
            println!("{id}: {difference}");
        }
    };
    let expected_decl = expected["declarations"]
        .as_array()
        .ok_or("C# declaration output is not an array")?;
    if expected_decl.len() != corpus.declarations.len() {
        return Err(format!(
            "C# output has {} declarations, expected {}",
            expected_decl.len(),
            corpus.declarations.len()
        ));
    }
    for (d, expected) in corpus.declarations.iter().zip(expected_decl) {
        check(
            &d.id,
            expected,
            json!({"id":d.id,"result":core_json(parsed[d.id.as_str()].dump_json())}),
        );
    }
    let files: Vec<_> = corpus
        .declarations
        .iter()
        .filter(|d| d.file)
        .map(|d| (d.id.clone(), d.json.clone()))
        .collect();
    check(
        "merge",
        &expected["merge"],
        core_json(TagDeclarations::merge(&files).dump_json()),
    );
    let expected_scripts = expected["scripts"]
        .as_array()
        .ok_or("C# script output is not an array")?;
    if expected_scripts.len() != corpus.scripts.len() {
        return Err(format!(
            "C# output has {} scripts, expected {}",
            expected_scripts.len(),
            corpus.scripts.len()
        ));
    }
    for (script, expected) in corpus.scripts.iter().zip(expected_scripts) {
        check(&script.id, expected, script_result(script, &parsed));
    }
    println!("Differential: {inputs} inputs, {fields} compared fields, {differences} differences");
    Ok(differences == 0)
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
