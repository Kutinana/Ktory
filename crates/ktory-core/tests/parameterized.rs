//! D26. A value in a tag has its own argument scope, never a dispatch.
use ktory_core::ast::{ParameterizedValue, TagId, TagValue};
use ktory_core::{lint, parse, Sequencer, TagDeclarations};

fn configured(value: &TagValue) -> &ParameterizedValue {
    let TagValue::Parameterized(p) = value else {
        panic!("expected a parameterized value, got {value:?}");
    };
    p
}

#[test]
fn values_are_scoped_and_preserve_scalars_quoted_strings_and_chain_boundaries() {
    let source = r#"#.cue(点(-12, 24.5, enabled=true), from=left, animation=fade(from=0, to=1, label="é, 😀 ) \"ok\""), empty=instant(), bare=fade, text='fade()').wait(1)"#;
    let script = parse(source).unwrap();
    assert_eq!(script.tags.len(), 2);
    let tag = &script.tags[0];
    assert_eq!(
        tag.source_range.3,
        source.split(".wait").next().unwrap().encode_utf16().count() as u32 + 1
    );
    let point = configured(&tag.positional_args[0]);
    assert_eq!(point.name, "点");
    assert_eq!(
        point.positional_args,
        [TagValue::Integer(-12), TagValue::Number(24.5)]
    );
    assert_eq!(point.named_args, [("enabled".into(), TagValue::Bool(true))]);
    let args = &tag.named_args;
    assert_eq!(args[0], ("from".into(), TagValue::String("left".into())));
    let fade = configured(&args[1].1);
    assert_eq!(fade.name, "fade");
    assert_eq!(
        fade.named_args,
        [
            ("from".into(), TagValue::Integer(0)),
            ("to".into(), TagValue::Integer(1)),
            ("label".into(), TagValue::String("é, 😀 ) \"ok\"".into())),
        ]
    );
    let empty = configured(&args[2].1);
    assert!(empty.positional_args.is_empty() && empty.named_args.is_empty());
    assert_eq!(args[3].1, TagValue::String("fade".into()));
    assert_eq!(args[4].1, TagValue::String("fade()".into()));
    assert_eq!(script.tags[1].name, "wait");
}

#[test]
fn defaults_choices_and_overrides_dispatch_only_the_outer_tag() {
    let mut session = Sequencer::from_source(
        "@speaker hero: en=Hero\n  .cue(animation=fade(from=0.25))\nhero: A\nhero: B .cue(animation=slide(from=left))\n#\n  + [Next] .cue(animation=instant())\n    : end"
    ).unwrap();
    for (index, expected) in ["fade", "slide"].iter().enumerate() {
        let turn = if index == 0 {
            session.start(None, None, None)
        } else {
            session.step(None)
        }
        .unwrap();
        let tags = &session.current_payload().unwrap().tags;
        assert_eq!(tags.len(), 1);
        assert_eq!(turn.tag_dispatches.concat(), *tags);
        let tag = &session.script()[tags[0]];
        assert_eq!(tag.name, "cue");
        assert_eq!(configured(&tag.named_args[0].1).name, *expected);
        assert!(turn
            .diagnostics
            .iter()
            .any(|t| t.message.contains(&format!("animation={expected}("))));
    }
    let script = session.script();
    assert_eq!(
        configured(&script[script.items[0].tags[0]].named_args[0].1).name,
        "instant"
    );
    let hero = script.speaker_for_tag(TagId(0), "Hero").unwrap();
    assert_eq!(hero.id.as_deref(), Some("hero"));
}

#[test]
fn structured_lists_validate_scalars_independently_of_argument_order() {
    for bad in ["a=1 b=2", "a="] {
        for args in [format!("{bad}, p=fade()"), format!("p=fade(), {bad}")] {
            let source = format!(": 😀 .cue({args})");
            let error = parse(&source).expect_err(&source);
            assert!(error.message.contains("Invalid value"), "{source}");
            let end = source.find(bad).unwrap() + bad.len();
            assert_eq!(
                error.column,
                source[..end].encode_utf16().count() as u32 + 1
            );
            assert!(lint(&source, None).iter().any(|d| d.column == error.column));
        }
    }
    // The permissive scalar-only syntax is still accepted in legacy scripts.
    let plain = parse("#.cue(a=1 b=2)").unwrap();
    assert_eq!(
        plain.tags[0].named_args[0].1,
        TagValue::String("1 b=2".into())
    );
    for source in ["#.cue(a='1 b=2', p=fade())", "#.cue(p=fade(), a='1 b=2')"] {
        assert!(parse(source).is_ok());
    }
}

#[test]
fn malformed_values_cannot_become_text_or_partial_dispatches() {
    for malformed in [
        ".cue(a=1 b=2, p=fade())",
        ".cue(p=fade(), a=1 b=2)",
        ".cue(p=fade(x=1, X=2))",
        ".cue(outer(child()))",
        ".cue(p=outer(child=inner(1)))",
        ".cue(p=fade(from=0)",
        ".cue(p=fade(",
        ".cue(p=fade(from=))",
        ".cue(,fade())",
        ".cue(a=1,,b=fade())",
        ".cue(a='ok' b=fade())",
        ".cue(p=fade()tail)",
        ".cue(p=fade()))",
        ".cue(p=fade()) ).next()",
        ".cue(p=fade())trailing.more",
        ".cue(p=fade(from=0, to=1), .wait(1).next()",
        ".cue(p=fade(from=.foo(0.5)),b=1).next()",
        ".cue(p=.fade(from=0, to=1))",
        ".cue(p=fade (from=0,to=1))",
        ".cue(p=fade(from=0 x=1))",
        ".cue(p=fade(x=0, , y=1))",
        ".cue(p=fade(x=1, =2))",
        ".cue(p=fade(x=1, bad name=2))",
        ".cue(p=fade(from=NaN))",
        ".cue(fade(Infinity))",
        ".cue(p=fade(from=1e400))",
        ".cue(p=fade(name=\"unterminated))",
    ] {
        for prefix in ["#", ": text ", "  "] {
            let source = format!(": first\n{prefix}{malformed}");
            let error = parse(&source).expect_err(&source);
            assert_eq!(error.line, 2, "{source}");
            assert!(error.column > 1, "{source}");
            assert!(lint(&source, None).iter().any(|d| d.line == 2), "{source}");
        }
    }
    let prefix = ": 😀 .cue(a=fade(x=0, ";
    let error = parse(&format!("{prefix}X=1))")).unwrap_err();
    assert_eq!(error.column, prefix.encode_utf16().count() as u32 + 1);
    let nested = "x(".repeat(30_000);
    assert!(parse(&format!("#.cue({nested}")).is_err());
}

#[test]
fn comment_markers_and_control_names_in_values_have_no_side_effects() {
    let mut session = Sequencer::from_source(
        r#"#.cue(wait(0), args=clock(source='voice)//sample'), label='//after') // outer"#,
    )
    .unwrap();
    let turn = session.start(None, None, None).unwrap();
    assert_eq!(turn.tag_dispatches.concat().len(), 1);
    let cue = &session.script().tags[0];
    let clock = configured(&cue.named_args[0].1);
    assert_eq!(clock.name, "clock");
    assert_eq!(
        clock.named_args[0].1,
        TagValue::String("voice)//sample".into())
    );
    assert_eq!(cue.named_args[1].1, TagValue::String("//after".into()));
    assert!(session.script().clock_declarations.is_empty());
    assert!(parse("#.cue(Infinity, value=fade(from='Infinity'))").is_ok());
    let text = parse(": A('test) .cue(a=fade()) // ok").unwrap();
    assert_eq!(text.tags.len(), 1);
}

#[test]
fn declarations_distinguish_values_from_strings_and_builtins_remain_scalar() {
    let decl = TagDeclarations::parse(r#"{"tags":{"custom":{"params":[{"name":"a","type":"parameterized"},{"name":"b","type":"any"},{"name":"c","type":"string"}]}}}"#)
        .declarations.unwrap();
    let errors = |input| {
        lint(input, Some(&decl))
            .into_iter()
            .filter(|d| d.code == "KTR_W011")
            .count()
    };
    assert_eq!(errors("#.custom(a=span(10), b=span(), c=span)"), 0);
    assert_eq!(errors("#.custom(a=span, b=42, c=span())"), 2);
    for input in [
        "#.wait(fade())",
        "#.clock(name=foo())",
        ": <.ruby(x())>text</.ruby>",
    ] {
        assert!(parse(input).is_err(), "{input}");
    }
}

#[test]
fn bound_scripts_enforce_depth_names_and_key_uniqueness() {
    let template = parse("#.cue(name(foo=0))").unwrap();
    let original = template.tags[0].positional_args[0].clone();
    for case in 0..5 {
        let mut changed = template.clone();
        let TagValue::Parameterized(p) = &mut changed.tags[0].positional_args[0] else {
            unreachable!()
        };
        match case {
            0 => p.name = "bad name".into(),
            1 => p.named_args.push(("FOO".into(), TagValue::Integer(1))),
            2 => p.named_args.push(("9bad".into(), TagValue::Integer(1))),
            3 => p.positional_args.push(TagValue::Number(f64::INFINITY)),
            _ => p.positional_args.push(original.clone()),
        }
        assert!(changed.validate_bound_script().is_err());
    }
}

#[test]
#[cfg(feature = "snapshots")]
fn fingerprint_tracks_the_inner_value_even_with_identical_source() {
    let mut script = parse(": A .cue(animation=fade(from=0.5))").unwrap();
    let mut first = Sequencer::new(script.clone());
    first.start(None, None, None).unwrap();
    let saved = first.export_snapshot().unwrap();
    assert!(!first.restore_snapshot(&saved).unwrap().script_changed);
    let TagValue::Parameterized(p) = &mut script.tags[0].named_args[0].1 else {
        unreachable!()
    };
    p.named_args[0].1 = TagValue::Number(0.7);
    assert!(
        Sequencer::new(script)
            .restore_snapshot(&saved)
            .unwrap()
            .script_changed
    );
}

#[test]
#[cfg(feature = "multi-file-projects")]
fn speaker_resolution_uses_the_tag_source_file() {
    let bundle = ktory_core::ProjectBundle {
        files: [
            (
                "_project.ktr",
                "@entry: main.ktr\n@speaker a: en=Shared\n  .look(style=fade())",
            ),
            (
                "main.ktr",
                "@speaker a: en=Local\n  .look(style=slide())\n#.show(a)\n=> b.ktr",
            ),
            ("b.ktr", "#.show(a)"),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v.into()))
        .collect(),
    };
    let script = bundle.compile(None, None).unwrap();
    let mut found = 0;
    for (index, tag) in script.tags.iter().enumerate() {
        if tag.name != "show" {
            continue;
        }
        let id = TagId(index as u32);
        let actor = script.speaker_for_tag(id, "a").unwrap();
        let look = &script[actor.default_tags[0]];
        let expected = if script.tag_file_path(id) == Some("main.ktr") {
            "slide"
        } else {
            "fade"
        };
        assert_eq!(configured(&look.named_args[0].1).name, expected);
        found += 1;
    }
    assert_eq!(found, 2);
}

#[test]
#[cfg(feature = "multi-file-projects")]
fn navigation_exports_current_file_parameterized_tags_once_with_utf16_ranges() {
    use ktory_core::json::Json;
    let bundle = ktory_core::ProjectBundle {
        files: [
            (
                "_project.ktr",
                "@entry: main.ktr\n@speaker a: en=Shared\n  .look(style=fade())",
            ),
            (
                "main.ktr",
                "a: text .plain\na: 😀 .cue(point(0,1),style=fade(to=1))\n#.showUi(0.5, animation=fade)\n=> b.ktr",
            ),
            ("b.ktr", "#.cue(style=slide())"),
        ]
        .into_iter()
        .map(|(k, v)| (k.into(), v.into()))
        .collect(),
    };
    let nav = bundle.inspect("main.ktr");
    let tags = nav.get("parameterizedTags").unwrap().as_array().unwrap();
    let expected = Json::parse(r#"{"name":"cue","positionalArgs":[{"name":"point","positionalArgs":[0,1],"namedArgs":{}}],"namedArgs":{"style":{"name":"fade","positionalArgs":[],"namedArgs":{"to":1}}},"line":2,"column":7,"endLine":2,"endColumn":40}"#).unwrap();
    let shorthand = Json::parse(r#"{"name":"showUi","positionalArgs":[0.5],"namedArgs":{"animation":"fade"},"line":3,"column":2,"endLine":3,"endColumn":30}"#).unwrap();
    assert_eq!(tags, &[expected, shorthand]);
    let header = bundle.inspect("_project.ktr");
    let tags = header.get("parameterizedTags").unwrap().as_array().unwrap();
    assert_eq!(tags.len(), 1);
    assert_eq!(tags[0].get("name"), Some(&Json::from("look")));
    assert_eq!(tags[0].get("line"), Some(&Json::from(3)));
    assert!(bundle
        .inspect_import("main.ktr")
        .get("parameterizedTags")
        .is_none());
}

#[test]
#[cfg(feature = "multi-file-projects")]
fn navigation_and_import_respect_local_tag_check_opt_out() {
    use ktory_core::json::Json;
    for end in ["", "\n-> absent.ktr"] {
        let bundle = ktory_core::ProjectBundle {
            files: [
                (
                    "main.ktr".to_owned(),
                    format!("@tagCheck: off\n#.cue(animation=custom()){end}"),
                ),
                ("other.ktr".to_owned(), ": normal".to_owned()),
            ]
            .into(),
        };
        for report in [
            bundle.inspect("main.ktr"),
            bundle.inspect_import("main.ktr"),
        ] {
            assert_eq!(report.get("tagCheckDisabled"), Some(&Json::Bool(true)));
        }
        assert_eq!(
            bundle.inspect("other.ktr").get("tagCheckDisabled"),
            Some(&Json::Bool(false))
        );
    }
}
