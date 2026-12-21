use ktory_core::{ProjectBundle, Sequencer, json::Json, runtime::StoryOutputKind};

fn project(files: &[(&str, &str)]) -> ProjectBundle {
    ProjectBundle {
        files: files
            .iter()
            .map(|(path, source)| (path.to_string(), source.to_string()))
            .collect(),
    }
}

const GLOBALS: &str = r#"
@secondaryLang: off
@tagCheck: off
@title: zh-Hans="磷光" | en="Phosphorescence"
@entry: main.ktr
@defaultLang: en
@speaker actor: en="Shared" | ja="共有"
  .portrait(shared, left)
"#;

#[test]
fn cross_file_calls_restore_scope_track_clocks_and_snapshot() {
    let files = project(&[
        ("_project.ktr", GLOBALS),
        (
            "main.ktr",
            r#"
@speaker actor: en="Local"
  .portrait(local, right)
#.clock(name="elapsed")
actor: Start
=> chapters/shop#market
actor: Back
-> end
=== market ===
  : Local market
"#,
        ),
        (
            "chapters/shop.ktr",
            r#"
=== market ===
  #.track(source="/songs/lyrics.ktr#lyrics", name="lyric").await
  actor: Market .at(value=0, clock="elapsed")
  -> return
"#,
        ),
        (
            "songs/lyrics.ktr",
            r#"
=== lyrics ===
  : Opening lyric
"#,
        ),
        ("unused.ktr", "=> chapter-with-no-file.ktr"),
    ]);
    let mut session = Sequencer::from_project(&files, None, None).unwrap();
    let script = session.script();
    let market = script
        .find_project_target("main.ktr", "chapters/shop#market")
        .unwrap();
    assert_eq!(
        (
            script[market].start_line_number,
            script[market].end_line_number
        ),
        (2, 5)
    );
    assert!(session.script().tag_check_disabled);
    assert_eq!(
        files.inspect("chapters/shop.ktr").get("tagCheckDisabled"),
        Some(&Json::Bool(true))
    );
    assert_eq!(
        session.script().project.as_ref().unwrap().title[1].1,
        "Phosphorescence"
    );
    assert_eq!(
        session
            .script()
            .project
            .as_ref()
            .unwrap()
            .paths()
            .collect::<Vec<_>>(),
        [
            "main.ktr",
            "chapters/shop.ktr",
            "songs/lyrics.ktr",
            "_project.ktr"
        ]
    );
    let start = session.start(None, Some("en"), Some("ja")).unwrap();
    let main = start
        .outputs
        .iter()
        .filter_map(|event| event.payload.as_ref())
        .next_back()
        .unwrap();
    assert_eq!(main.content(), "Start");
    assert_eq!(main.speaker_name.as_ref().unwrap().primary.content, "Local");
    assert_eq!(
        &session.script()[main.tags[0]].positional_args[0],
        &ktory_core::ast::TagValue::String("local".into())
    );

    let turn = session.step(None).unwrap();
    assert!(turn.outputs.iter().any(|output| {
        !output.is_main
            && output.payload.as_ref().is_some_and(|value| {
                value.content() == "Opening lyric"
                    && value.file_path.as_deref() == Some("songs/lyrics.ktr")
            })
    }));
    let market = turn
        .outputs
        .iter()
        .rev()
        .find_map(|event| {
            event
                .payload
                .as_ref()
                .filter(|payload| payload.content() == "Market")
        })
        .unwrap();
    assert_eq!(market.file_path.as_deref(), Some("chapters/shop.ktr"));
    assert_eq!(
        market.speaker_name.as_ref().unwrap().primary.content,
        "Shared"
    );
    assert!(market.speaker_name.as_ref().unwrap().secondary.is_none());
    assert_eq!(
        &session.script()[market.tags[0]].positional_args[0],
        &ktory_core::ast::TagValue::String("shared".into())
    );
    let snapshot = session.export_snapshot().unwrap();
    assert!(snapshot.contains(r#""filePath":"chapters/shop.ktr""#));

    let mut resumed = Sequencer::from_project(&files, None, None).unwrap();
    let restored = resumed.restore_snapshot(&snapshot).unwrap();
    assert!(!restored.script_changed);
    assert!(
        restored
            .turn
            .outputs
            .iter()
            .any(|event| event.kind == StoryOutputKind::SnapshotRestored)
    );
    assert_eq!(resumed.export_snapshot().unwrap(), snapshot);
    let returned = resumed.step(None).unwrap();
    let payload = returned
        .outputs
        .iter()
        .find_map(|event| event.payload.as_ref())
        .unwrap();
    assert_eq!(payload.content(), "Back");
    assert_eq!(
        payload.speaker_name.as_ref().unwrap().primary.content,
        "Local"
    );
    assert_eq!(resumed.current_file_path(), Some("main.ktr"));

    let mut edited = files.clone();
    edited
        .files
        .get_mut("chapters/shop.ktr")
        .unwrap()
        .push_str("\n// edit");
    let mut revised = Sequencer::from_project(&edited, None, None).unwrap();
    assert!(revised.restore_snapshot(&snapshot).unwrap().script_changed);
}

#[test]
fn option_consumption_and_section_end_stay_within_the_file() {
    let files = project(&[
        ("main.ktr", "\n#choice\n  * [Main] -> ./Other#act\n"),
        (
            "Other.ktr",
            "=== act ===\n  #choice\n    * [Other] -> end\n: Other tail",
        ),
    ]);
    let mut session = Sequencer::from_project(&files, None, None).unwrap();
    session.start(None, None, None).unwrap();
    let next = session.submit_choice("Main", None).unwrap();
    let choice = next
        .outputs
        .iter()
        .find_map(|event| event.choice.as_ref())
        .unwrap();
    assert_eq!(choice.file_path.as_deref(), Some("Other.ktr"));
    assert!(!choice.options[0].is_consumed);
    let snapshot = Json::parse(&session.export_snapshot().unwrap()).unwrap();
    assert_eq!(
        snapshot.get("visited").unwrap().as_array().unwrap()[0]
            .get("filePath")
            .unwrap()
            .as_str(),
        Some("main.ktr")
    );
    let end = session.submit_choice("Other", None).unwrap();
    assert!(end.outputs.iter().any(|output| {
        output.payload.as_ref().is_some_and(|payload| {
            payload.content() == "Other tail" && payload.file_path.as_deref() == Some("Other.ktr")
        })
    }));
}

#[test]
fn validates_namespace_root_escapes_missing_sections_and_global_whitelist() {
    for (target, reason) in [
        ("elsewhere", "not found in file"),
        ("../other.ktr", "escapes"),
        ("bad.txt", ".ktr extension"),
        ("./_project.ktr", "only contains project declarations"),
        ("./ch#missing", "Section 'missing'"),
        ("./Ch.ktr", "different casing"),
    ] {
        let source = format!("-> {target}");
        let error = project(&[
            ("main.ktr", &source),
            ("ch.ktr", "=== elsewhere ===\n  : hidden"),
        ])
        .compile(None, None)
        .unwrap_err();
        assert_eq!(error.params.path.as_deref(), Some("main.ktr"), "{target}");
        assert!(error.message.contains(reason), "{target}: {error:?}");
        assert_eq!(error.line, 1);
    }

    for source in [
        ": dialogue",
        ".bg(room)",
        "@bogus: en",
        "=== Scene ===",
        "  .portrait(actor)",
    ] {
        let error = project(&[("main.ktr", ": ok"), ("_project.ktr", source)])
            .compile(None, None)
            .unwrap_err();
        assert_eq!(error.params.path.as_deref(), Some("_project.ktr"));
        assert_eq!(error.line, 1);
    }

    let files = project(&[
        ("main.ktr", "-> /chapters/ch.ktr"),
        ("chapters/ch.ktr", ": sub\n-> ../Chapter.KTR"),
        ("Chapter.KTR", ": Upper"),
        ("chapter.KTR", ": Lower"),
    ]);
    let (mut session, turn) = Sequencer::start_project(&files, None, None, None, None).unwrap();
    assert_eq!(
        turn.unwrap().outputs[0].payload.as_ref().unwrap().content(),
        "sub"
    );
    assert_eq!(
        session.step(None).unwrap().outputs[0]
            .payload
            .as_ref()
            .unwrap()
            .content(),
        "Upper"
    );

    let flexible = project(&[
        (
            "_project.ktr",
            "@Entry : main.ktr\n@Title ： zh-Hans=\"磷光\" | en=\"Phosphorescence\"\n",
        ),
        ("main.ktr", ": ok"),
    ])
    .compile(None, None)
    .unwrap();
    assert_eq!(flexible.project.as_ref().unwrap().title[0].1, "磷光");

    let bad_title = project(&[("_project.ktr", "@title: broken"), ("main.ktr", ": ok")])
        .compile(None, None)
        .unwrap_err();
    assert_eq!(bad_title.params.path.as_deref(), Some("_project.ktr"));
    assert!(bad_title.message.contains("@title"));
    assert!(!bad_title.message.contains("speaker"));
}

#[test]
fn option_ids_remain_stable_when_other_files_are_added() {
    let base = project(&[
        ("main.ktr", "-> chapters/shop.ktr"),
        ("chapters/shop.ktr", "#choice\n  * [Buy]\n    : Bought\n"),
    ])
    .compile(None, None)
    .unwrap();
    let expanded = project(&[
        ("main.ktr", "=> chapters/a_intro.ktr\n-> chapters/shop.ktr"),
        ("chapters/a_intro.ktr", ": Intro\n-> return"),
        ("chapters/shop.ktr", "#choice\n  * [Buy]\n    : Bought\n"),
    ])
    .compile(None, None)
    .unwrap();
    assert_eq!(base.items[0].id, "chapters/shop.ktr:option-2");
    assert_eq!(expanded.items[0].id, base.items[0].id);
}

#[test]
fn import_skips_navigation_but_preserves_project_validation_and_metadata() {
    let mut files = project(&[
        ("_project.ktr", GLOBALS),
        ("main.ktr", "=> shop.ktr#Open\n: Home"),
        (
            "shop.ktr",
            "=== Open ===\n  : '''A\nline'''\n  => side.ktr\n  -> return",
        ),
        ("side.ktr", ": Aside"),
        (
            "unused.ktr",
            "=== Broken ===\n  -> bad.txt\n=== Later ===\n  : Still here",
        ),
    ]);
    for broken in [false, true] {
        if broken {
            files
                .files
                .get_mut("main.ktr")
                .unwrap()
                .push_str("\n-> missing.ktr");
        }
        let view = files.inspect("main.ktr");
        assert_eq!(
            view.get("diagnostics").unwrap().as_array().unwrap().len(),
            usize::from(broken)
        );
        assert_eq!(
            view.get("definitions").unwrap().as_array().unwrap(),
            &[Json::parse(
                r#"{"line":1,"target":"shop.ktr#Open","filePath":"shop.ktr","targetLine":1}"#
            )
            .unwrap()]
        );
        for file in view.get("files").unwrap().as_array().unwrap() {
            let path = file.get("filePath").unwrap().as_str().unwrap();
            let analysis = ktory_core::analyze(&files.files[path]);
            assert_eq!(file.get("sections"), analysis.get("sections"), "{path}");
        }
        for current in files.files.keys() {
            let full = files.inspect(current);
            let report = files.inspect_import(current);
            for key in ["diagnostics", "titles", "tagCheckDisabled"] {
                assert_eq!(report.get(key), full.get(key));
            }
            assert!(report.get("definitions").is_none() && report.get("files").is_none());
        }
    }
}

#[test]
fn importing_a_speaker_does_not_import_the_entry_locale() {
    let files = project(&[
        ("_project.ktr", "@speaker a: ja=名前 | en=Name"),
        ("main.ktr", "@defaultLang: en\n-> chapter.ktr"),
        ("chapter.ktr", "a: こんにちは\n  @en: Hello"),
    ]);
    let mut session = Sequencer::from_project(&files, None, None).unwrap();
    session.start(None, None, None).unwrap();
    assert_eq!(session.requested_language(), Some("en"));
    let line = session.current_payload().unwrap();
    assert_eq!(line.content(), "こんにちは");
    assert_eq!(line.text.primary.actual_language, None);
    assert_eq!(line.text.primary.requested_language, None);
    assert_eq!(line.speaker_name.as_ref().unwrap().primary.content, "名前");
    session.set_language(Some("en")).unwrap();
    assert_eq!(session.current_payload().unwrap().content(), "Hello");
    session.set_language(None).unwrap();
    assert_eq!(session.current_payload().unwrap().content(), "こんにちは");

    let files = project(&[
        (
            "_project.ktr",
            "@defaultLang: ja\n@speaker a: en=Name | ja=名前",
        ),
        ("main.ktr", "a: こんにちは\n  @en: Hello"),
    ]);
    let mut session = Sequencer::from_project(&files, None, None).unwrap();
    session.start(None, None, None).unwrap();
    assert_eq!(session.default_language(), Some("ja"));
    let line = session.current_payload().unwrap();
    assert_eq!(line.text.primary.actual_language.as_deref(), Some("ja"));
    assert_eq!(line.speaker_name.as_ref().unwrap().primary.content, "名前");
}
