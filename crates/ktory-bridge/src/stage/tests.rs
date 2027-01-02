use super::*;

fn subset(actual: &Json, expected: &Json) {
    match expected {
        Json::Object(fields) => {
            for (key, value) in fields {
                subset(actual.get(key).unwrap_or(&Json::Null), value);
            }
        }
        Json::Array(items) => {
            let values = actual.as_array().unwrap();
            assert_eq!(values.len(), items.len());
            for (a, e) in values.iter().zip(items) {
                subset(a, e);
            }
        }
        Json::Number(_) => assert_eq!(numeric(actual), numeric(expected)),
        _ => assert_eq!(actual, expected),
    }
}

#[test]
fn stage_v1_shared_contract() {
    let fixture = Json::parse(include_str!(
        "../../../ktory-conformance/stage/stage-v1.json"
    ))
    .unwrap();
    for case in fixture.get("cases").unwrap().as_array().unwrap() {
        let mut reducer = StageStateReducer::default();
        for beat in case.get("beats").unwrap().as_array().unwrap() {
            let line = numeric(beat.get("line").unwrap()).unwrap() as u32;
            let mut frame = reducer.beat(
                text(beat, "kind"),
                beat.get("speakerId")
                    .and_then(Json::as_str)
                    .or_else(|| flag(beat, "speaker").then_some("")),
                line,
                beat.get("tags").unwrap().as_array().unwrap(),
                false,
            );
            let lines = frame
                .get("warnings")
                .unwrap()
                .as_array()
                .unwrap()
                .iter()
                .map(|w| w.get("line").unwrap().clone())
                .collect();
            set(&mut frame, "warnings", Json::Array(lines));
            let Json::Object(fields) = beat.get("expect").unwrap() else {
                panic!()
            };
            for (k, v) in fields {
                subset(frame.get(k).unwrap_or_else(|| reducer.get(k)), v);
            }
            reducer = StageStateReducer::restore(&reducer.state.stringify()).unwrap();
        }
    }
}

use ktory_core::runtime::{MultiTrackPresentationController, Sequencer};

#[test]
fn host_timing_only_extends_the_active_directive() {
    for (source, enabled, automatic, minimum) in [
        ("#.bg(shore, 2)", false, 0.0, 0.0),
        ("#.bg(shore, 2).wait(1).next(0.2)", true, 2.0, 1.0),
        ("#.fadeOut(white, 1).next(3).wait(2)", true, 3.0, 2.0),
        ("#.cg(still).skippable(false)", true, 0.6, 0.6),
        ("#.bg(bad, transition=no).next(0.1)", true, 0.1, 0.0),
    ] {
        let mut seq = Sequencer::new(ktory_core::parse(&format!("{source}\n: Next")).unwrap());
        seq.start(None, None, None).unwrap();
        let mut policy = MultiTrackPresentationController::default();
        if enabled {
            policy.directive_timing = Some(timing);
        }
        policy.synchronize(&mut seq).unwrap();
        if automatic > 0.0 {
            let main = policy.get_controller("root").unwrap();
            assert_eq!(main.auto_advance_duration(), automatic);
            assert_eq!(main.minimum_hold_duration(), minimum);
            policy.update(&mut seq, automatic - 0.01).unwrap();
            assert_eq!(
                seq.current_payload().unwrap().step_type,
                StepType::Directive
            );
            policy.update(&mut seq, 0.02).unwrap();
        }
        assert_eq!(seq.current_payload().unwrap().content(), "Next");
    }
}

#[test]
fn ordered_frames_use_dispatches_once_and_ignore_refresh_and_restore() {
    let source="@defaultLang: en\n@speaker robot: en=\"Orbit\"\n  .portrait(bot, right)\nrobot: Hello\n  @ja: やあ\n  .expression(happy).voice(a).playSe(b).custom()\n#choice\n  + [Go] .playSe(c)\n    : Next .flash()";
    let mut seq = Sequencer::new(ktory_core::parse(source).unwrap());
    let mut stage = StageStateReducer::default();
    let turn = seq.start(None, None, None).unwrap();
    let frames = stage.frames(seq.script(), &turn);
    assert_eq!(frames.len(), 1);
    let first = frames.values().next().unwrap();
    subset(first, &Json::parse(r#"{"state":{"activeSpeaker":"robot","portraits":{"right":{"expression":"happy"}}},"shots":[{"id":"a"},{"id":"b"}],"warnings":[]}"#).unwrap());
    let snapshot = seq.export_snapshot().unwrap();
    let refresh = seq.set_language_output(Some("ja"), None).unwrap();
    assert!(stage.frames(seq.script(), &refresh).is_empty());
    let restore = seq.restore_snapshot(&snapshot).unwrap();
    assert!(stage.frames(seq.script(), &restore.turn).is_empty());
    let menu = seq
        .step_with_token(&seq.current_presentation_token())
        .unwrap();
    let frames = stage.frames(seq.script(), &menu);
    assert_eq!(text(frames.values().next().unwrap(), "kind"), "choice");
    let selected = seq
        .submit_choice_with_token("Go", &seq.current_presentation_token())
        .unwrap();
    let frames = stage.frames(seq.script(), &selected);
    let shots: Vec<_> = frames
        .values()
        .flat_map(|f| f.get("shots").unwrap().as_array().unwrap())
        .map(|s| text(s, "name"))
        .collect();
    assert_eq!(shots, ["playse", "flash"]);
}

#[test]
fn auxiliary_effects_do_not_clear_the_main_speaker_or_delay_main() {
    let source = "@defaultLang: en\n@speaker actor: en=\"Orbit\"\n  .portrait(hero)\n#.track(source=Fx)\nactor: A\n=== Fx ===\n  #.playSe(a)\n  #.bg(sea, 3)\n  : Echo .playSe(b)\n  -> end";
    let mut seq = Sequencer::new(ktory_core::parse(source).unwrap());
    let turn = seq.start(None, None, None).unwrap();
    let mut stage = StageStateReducer::default();
    let frames = stage.frames(seq.script(), &turn);
    let shots: Vec<_> = frames
        .values()
        .flat_map(|f| f.get("shots").unwrap().as_array().unwrap())
        .map(|s| text(s, "id"))
        .collect();
    assert_eq!(shots, ["a", "b"]);
    assert!(frames
        .values()
        .all(|f| f.get("hold").and_then(numeric) == Some(0.0)));
    assert_eq!(text(stage.get("bg"), "id"), "sea");
    assert_eq!(text(&stage.state, "activeSpeaker"), "actor");
}

#[test]
fn dispatches_cannot_jump_over_an_awaited_auxiliary_output() {
    let source = "#.playSe(before).track(source=Aside).await.playSe(after)\n: Main\n=== Aside ===\n  : Aux .playSe(side)\n  -> end";
    let mut seq = Sequencer::new(ktory_core::parse(source).unwrap());
    let turn = seq.start(None, None, None).unwrap();
    let frames = StageStateReducer::default().frames(seq.script(), &turn);
    let shots: Vec<_> = frames
        .values()
        .flat_map(|frame| frame.get("shots").unwrap().as_array().unwrap())
        .map(|shot| text(shot, "id"))
        .collect();
    assert_eq!(shots, ["before", "side", "after"]);
}

#[test]
fn a_clock_reset_splits_actions_without_clearing_the_same_line_twice() {
    let source = ": Hi .clock(name=m,source=music.position).portrait(a).voice(v).resetClock(m).portrait(b,right).playSe(c)";
    let mut seq = Sequencer::new(ktory_core::parse(source).unwrap());
    let turn = seq.start(None, None, None).unwrap();
    let mut stage = StageStateReducer::default();
    let frames = stage.frames(seq.script(), &turn);
    let reset = turn
        .deliveries
        .iter()
        .position(|d| d.kind == TurnDeliveryKind::ClockReset)
        .unwrap();
    let (first, before) = frames.first_key_value().unwrap();
    let (last, after) = frames.last_key_value().unwrap();
    assert!(*first < reset && reset < *last);
    subset(
        before,
        &Json::parse(r#"{"kind":"line","shots":[{"id":"v"}]}"#).unwrap(),
    );
    subset(after, &Json::parse(r#"{"kind":"dispatch","state":{"portraits":{"left":{"id":"a"},"right":{"id":"b"}}},"shots":[{"id":"c"}]}"#).unwrap());
}

fn step(seq: &mut Sequencer, stage: &mut StageStateReducer) -> Json {
    let turn = seq
        .step_with_token(&seq.current_presentation_token())
        .unwrap();
    let mut frames = stage.frames(seq.script(), &turn);
    assert_eq!(frames.len(), 1);
    frames.pop_first().unwrap().1
}

fn check(frame: &Json, expected: &str) {
    subset(frame, &Json::parse(expected).unwrap());
}

#[test]
fn persistent_speakers_restore_their_pose_and_follow_the_voice() {
    let source = r#"@defaultLang: en
@speaker Saki: en="Alice"
  .portrait(Casual, left, 4, 1, 80, flip=true).playSe(bell)
@speaker Yuki: en="Bob"
  .portrait(Shade, right)
#.portraitEnter(Saki, id=Winter, side=center, animation=Scale(from=1, TO=1.2)).portraitEnter(Yuki, animation=fade(to=0.7))
Alice: Hi .expression(smile)
: Silence
Yuki: Yes .portraitMotion(nod)
#.portraitExit(Saki, animation=slide(to=left, seconds=0.45))
Saki: Bye
#.portraitExit()
: Done"#;
    let mut seq = Sequencer::new(ktory_core::parse(source).unwrap());
    let mut stage = StageStateReducer::default();
    let turn = seq.start(None, None, None).unwrap();
    let first = stage.frames(seq.script(), &turn).pop_first().unwrap().1;
    check(
        &first,
        r#"{
        "state":{"portraits":{
            "center":{"name":"portrait","speaker":"Saki","defaultId":"Casual","id":"Winter","scale":96,"x":4,"flip":true},
            "right":{"speaker":"Yuki","id":"Shade","opacity":0.7}
        }},
        "shots":[],"animations":[
            {"target":"center","entering":true,"name":"scale","from":1,"to":1.2,"seconds":0.3},
            {"target":"right","name":"fade","from":0,"to":0.7}
        ],"warnings":[],"hold":0
    }"#,
    );
    let frame = step(&mut seq, &mut stage);
    check(
        &frame,
        r#"{"state":{"activeSpeaker":"Saki","portraits":{"left":null,"center":{"expression":"smile","scale":96},"right":{"id":"Shade"}}},"shots":[{"id":"bell"}]}"#,
    );
    assert!(frame.get("animations").is_none());
    let snapshot = seq.export_snapshot().unwrap();
    let saved = stage.snapshot();
    let mut other = StageStateReducer::restore(&saved).unwrap();
    assert_eq!(saved, other.snapshot());
    assert!(!saved.contains("animation"));
    let refresh = seq.restore_snapshot(&snapshot).unwrap();
    assert!(other.frames(seq.script(), &refresh.turn).is_empty());
    let narration = step(&mut seq, &mut other);
    check(
        &narration,
        r#"{"state":{"activeSpeaker":"","portraits":{"center":{"id":"Winter","scale":96,"expression":"smile"},"right":{"id":"Shade","opacity":0.7}}}}"#,
    );
    assert!(narration.get("animations").is_none());
    check(
        &step(&mut seq, &mut other),
        r#"{"state":{"activeSpeaker":"Yuki"},"shots":[{"name":"portraitmotion","side":"right"}]}"#,
    );
    check(
        &step(&mut seq, &mut other),
        r#"{"state":{"portraits":{"center":null,"right":{"id":"Shade"}}},"portraitExit":{"center":0.45},"animations":[{"name":"slide","direction":"left","entering":false,"seconds":0.45}]}"#,
    );
    // After exit the speaker's ordinary one-line portrait is in effect again.
    check(
        &step(&mut seq, &mut other),
        r#"{"state":{"portraits":{"left":{"id":"Casual"},"right":{"id":"Shade"}}}}"#,
    );
    check(
        &step(&mut seq, &mut other),
        r#"{"state":{"portraits":{"left":{"id":"Casual"},"right":null}},"animations":[{"target":"right","name":"fade","from":1,"to":0}]}"#,
    );
    check(
        &step(&mut seq, &mut other),
        r#"{"state":{"portraits":{"left":null,"right":null}}}"#,
    );
}

#[test]
fn file_local_speaker_layout_wins_over_shared_and_sibling_declarations() {
    let files = Json::object([
        (
            "_project.ktr",
            "@defaultLang: en\n@speaker a: en=First\n  .portrait(A, left)".into(),
        ),
        ("main.ktr", "#.portraitEnter(a)\n-> second.ktr".into()),
        (
            "second.ktr",
            "@speaker a: en=Second\n  .portrait(B, right)\n#.portraitEnter(a)".into(),
        ),
    ]);
    let script = ktory_core::ProjectBundle::from_json(&files)
        .unwrap()
        .compile(None, None)
        .unwrap();
    let mut seq = Sequencer::new(script);
    let mut stage = StageStateReducer::default();
    let turn = seq.start(None, None, None).unwrap();
    let first = stage.frames(seq.script(), &turn).pop_first().unwrap().1;
    check(
        &first,
        r#"{"state":{"portraits":{"left":{"id":"A"}}},"warnings":[]}"#,
    );
    check(
        &step(&mut seq, &mut stage),
        r#"{"state":{"portraits":{"left":null,"right":{"id":"B"}}},"warnings":[]}"#,
    );
}

#[test]
fn bad_presets_warn_without_changing_state_or_preventing_sibling_tags() {
    for bad in [
        "portraitEnter(nobody)",
        "portraitEnter(a, id=A, animation=fade(from=left))",
        "portraitEnter(a, id=A, animation=jump(to=top))",
        "portraitEnter(a, id=A, animation=fade(0.3))",
        "portraitEnter(a, id=A, animation=scale(to=0))",
        "portraitExit(animation=slide(from=left))",
        "portraitExit(animation=instant(seconds=0))",
        "showUi(animation=jump(height=1.1))",
        "hideUi(animation=fade(easing=bad))",
        "hideUi(0.2, animation=fade)",
    ] {
        let source = format!("\n#.{bad}.playSe(bell)");
        let mut seq = Sequencer::new(ktory_core::parse(&source).unwrap());
        let mut stage = StageStateReducer::default();
        let saved = stage.snapshot();
        let turn = seq.start(None, None, None).unwrap();
        let first = stage.frames(seq.script(), &turn).pop_first().unwrap().1;
        assert_eq!(stage.snapshot(), saved, "{bad}");
        check(
            &first,
            r#"{"warnings":[{"line":2}],"shots":[{"id":"bell"}]}"#,
        );
        assert!(first.get("animations").is_none(), "{bad}");
    }
}

#[test]
fn ui_reuses_presets_and_custom_animation_keeps_its_arguments() {
    let source = r#"#.showUi(animation=scale(to=1.25, seconds=0))
#.hideUi(animation=jump(to=RIGHT, easing=EASEOUT))
#.showUi(animation=Fade(to=0.75))
#.portraitEnter(a, id=hero, animation=Memory(noise=0.2, Grain=true))
#.portraitEnter(b, id=other, animation=instant)
: Hi .portraitExit()
#.portraitClear()"#;
    let mut seq = Sequencer::new(ktory_core::parse(source).unwrap());
    let mut stage = StageStateReducer::default();
    let turn = seq.start(None, None, None).unwrap();
    let first = stage.frames(seq.script(), &turn).pop_first().unwrap().1;
    check(
        &first,
        r#"{"state":{"uiSeconds":0,"uiScale":1.25,"uiOpacity":1},"animations":[{"target":"ui","name":"scale","seconds":0,"from":0.9,"to":1.25}]}"#,
    );
    check(
        &step(&mut seq, &mut stage),
        r#"{"state":{"hidden":true,"uiSeconds":0.25},"animations":[{"target":"ui","name":"jump","direction":"right","easing":"easeOut","height":0.04}]}"#,
    );
    check(
        &step(&mut seq, &mut stage),
        r#"{"state":{"hidden":false,"uiScale":1,"uiOpacity":0.75},"animations":[{"target":"ui","name":"fade","easing":"easeInOut"}]}"#,
    );
    check(
        &step(&mut seq, &mut stage),
        r#"{"warnings":[{"line":4,"customAnimation":"Memory"}],"animations":[{"target":"left","name":"fade","custom":{"name":"Memory","positionalArgs":[],"namedArgs":{"noise":0.2,"Grain":true}}}]}"#,
    );
    check(
        &step(&mut seq, &mut stage),
        r#"{"state":{"portraits":{"left":{"speaker":"b","id":"other"}}},"animations":[{"target":"left","name":"instant","seconds":0}]}"#,
    );
    check(
        &step(&mut seq, &mut stage),
        r#"{"state":{"portraits":{"left":{"id":"other"}}},"warnings":[{"line":6}]}"#,
    );
    check(
        &step(&mut seq, &mut stage),
        r#"{"state":{"portraits":{"left":null}},"warnings":[]}"#,
    );
}

#[test]
fn speaker_defaults_survive_cross_target_overrides_and_moves() {
    let src = r#"@speaker left: en=Alice
  .portrait(A,right).expression(smile)
@speaker b: en=Bob
  .portrait(B,left)
#.portraitEnter(left).portraitEnter(b)
Alice: Hello .expression(sad)
: Wait
b: Yes .portraitMotion(nod,left)
#.portraitEnter(left,side=center)
Alice: Again .expression(shock,b)
#.portraitExit(left)
#.portraitEnter(left)
: Done"#;
    let mut seq = Sequencer::new(ktory_core::parse(src).unwrap());
    let mut stage = StageStateReducer::default();
    let turn = seq.start(None, None, None).unwrap();
    stage.frames(seq.script(), &turn);
    check(
        &stage.state,
        r#"{"portraits":{"right":{"expression":"smile"}}}"#,
    );
    for _ in 0..2 {
        check(
            &step(&mut seq, &mut stage),
            r#"{"state":{"portraits":{"right":{"expression":"sad"}}}}"#,
        );
    }
    let mut stage = StageStateReducer::restore(&stage.snapshot()).unwrap();
    check(
        &step(&mut seq, &mut stage),
        r#"{"shots":[{"speaker":"left","side":"right"}],"state":{"activeSpeaker":"b"}}"#,
    );
    check(
        &step(&mut seq, &mut stage),
        r#"{"state":{"portraits":{"center":{"expression":"sad"}}}}"#,
    );
    check(
        &step(&mut seq, &mut stage),
        r#"{"state":{"portraits":{"center":{"expression":"smile"},"left":{"expression":"shock"}}}}"#,
    );
    step(&mut seq, &mut stage);
    check(
        &step(&mut seq, &mut stage),
        r#"{"state":{"portraits":{"right":{"expression":"smile"}}}}"#,
    );
}

#[test]
fn legacy_saves_recover_only_a_known_actor_from_the_active_slot() {
    for (portrait, expected) in [
        (r#"{"id":"A","speaker":"right"}"#, "right"),
        (r#"{"id":"A"}"#, ""),
    ] {
        let mut state = StageStateReducer::default().state;
        portraits::remove(&mut state, "activeSpeaker");
        set(&mut state, "speakerSide", "left".into());
        set(
            &mut state,
            "portraits",
            Json::object([("left", Json::parse(portrait).unwrap())]),
        );
        let restored = StageStateReducer::restore(&state.stringify()).unwrap();
        assert_eq!(text(&restored.state, "activeSpeaker"), expected);
        assert!(restored.state.get("speakerSide").is_none());
    }
}
