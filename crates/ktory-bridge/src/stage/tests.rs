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
                flag(beat, "speaker"),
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
    subset(first, &Json::parse(r#"{"state":{"speakerSide":"right","portraits":{"right":{"expression":"happy"}}},"shots":[{"id":"a"},{"id":"b"}],"warnings":[]}"#).unwrap());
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
    assert_eq!(text(&stage.state, "speakerSide"), "left");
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
