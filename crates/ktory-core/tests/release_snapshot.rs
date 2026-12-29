#![cfg(feature = "snapshots")]

use ktory_core::{parse, runtime::RuntimeErrorKind, Sequencer};

fn story(source: &str) -> Sequencer {
    Sequencer::new(parse(source).unwrap())
}

fn save_second(source: &str) -> (String, String) {
    let mut s = story(source);
    let baseline = s.export_release_baseline();
    s.start(None, None, None).unwrap();
    s.step(None).unwrap();
    (baseline, s.export_snapshot().unwrap())
}

const OLD: &str = ": 甲\n: 乙\n: 丙\n: 丁";

#[test]
fn insertion_deletion_and_new_continuation_follow_the_saved_beat() {
    let (baseline, save) = save_second(OLD);
    assert!(!baseline.contains('乙'));
    for (source, next) in [
        (": 新\n: 甲\n: 乙\n: 丙\n: 丁", "丙"),
        (": 乙\n: 丙\n: 丁", "丙"),
        (": 新\n: 乙\n: 新增\n: 丁", "新增"),
        (": 丁\n: 丙\n: 乙\n: 甲", "甲"),
    ] {
        let mut s = story(source);
        let map = s.build_snapshot_migration(&baseline).unwrap();
        let restored = s.restore_release_snapshot(&save, Some(&map)).unwrap();
        assert!(restored.script_changed);
        assert_eq!(s.current_payload().unwrap().content(), "乙");
        let new_save = s.export_snapshot().unwrap();
        assert_ne!(save, new_save);
        assert!(
            !s.restore_release_snapshot(&new_save, None)
                .unwrap()
                .script_changed
        );
        assert_eq!(s.export_snapshot().unwrap(), new_save);
        s.step(None).unwrap();
        assert_eq!(s.current_payload().unwrap().content(), next);
    }
}

#[test]
fn never_guess_or_replace_a_running_session() {
    let (baseline, save) = save_second(OLD);
    let wrong = story(": 旧\n: 乙")
        .build_snapshot_migration(&baseline)
        .unwrap();
    for source in [
        ": 甲\n: 丙\n: 丁",
        ": 甲\n: 乙\n: 乙\n: 丙",
        ": 甲\n: 乙 .effect(2)\n: 丙",
        ": 甲\n: 丙\n=== aside ===\n  : 乙",
    ] {
        let mut s = story(source);
        s.start(None, None, None).unwrap();
        let active = s.export_snapshot().unwrap();
        let token = s.current_session_id().to_owned();
        let map = s.build_snapshot_migration(&baseline).unwrap();
        for data in [None, Some("{}"), Some(wrong.as_str()), Some(map.as_str())] {
            let error = s.restore_release_snapshot(&save, data).unwrap_err();
            assert_eq!(error.kind, RuntimeErrorKind::Snapshot);
            assert_eq!(s.current_session_id(), token);
            assert_eq!(s.export_snapshot().unwrap(), active);
        }
    }
}

#[test]
fn remap_branch_loop_and_pending_options_by_identity() {
    let mut original = story("#choice.loop\n  * [钥匙]\n    : 拿起\n  + [信]\n    : 阅读");
    let baseline = original.export_release_baseline();
    original.start(None, None, None).unwrap();
    let key = original.current_choice().unwrap().options[0].id.clone();
    original.submit_choice(&key, None).unwrap();
    let in_branch = original.export_snapshot().unwrap();
    original.step(None).unwrap();
    let in_menu = original.export_snapshot().unwrap();

    let mut s =
        story(": 新\n#choice.loop\n  + [信]\n    : 阅读\n  * [钥匙]\n    : 之前\n    : 拿起");
    let map = s.build_snapshot_migration(&baseline).unwrap();
    for snapshot in [&in_branch, &in_menu] {
        s.restore_release_snapshot(snapshot, Some(&map)).unwrap();
        if snapshot == &in_branch {
            assert_eq!(s.current_payload().unwrap().content(), "拿起");
            s.step(None).unwrap();
        }
        let options = &s.current_choice().unwrap().options;
        assert_eq!(options[1].label(), "钥匙");
        assert!(options[1].is_consumed && !options[1].can_select);
        assert_eq!(options[0].label(), "信");
        assert!(options[0].can_select);
        let letter = options[0].id.clone();
        s.submit_choice(&letter, None).unwrap();
        assert_eq!(s.current_payload().unwrap().content(), "阅读");
    }
}

#[cfg(feature = "multi-file-projects")]
#[test]
fn retained_auxiliary_and_cross_file_return_are_both_remapped() {
    use ktory_core::ProjectBundle;
    let create = |prefix: &str| {
        let main = format!("{prefix}#.clock(name=t)\n: Intro\n=> side#market\n: Back");
        let side = format!(
            "=== market ===\n  {prefix}#.track(source=\"song#lyrics\", name=lyric).await\n  : Market .at(value=0, clock=t)\n  -> return"
        );
        let lyrics = format!("=== lyrics ===\n  {prefix}: Chord");
        let files = ProjectBundle {
            files: [
                ("main.ktr".into(), main),
                ("side.ktr".into(), side),
                ("song.ktr".into(), lyrics),
            ]
            .into_iter()
            .collect(),
        };
        Sequencer::from_project(&files, None, None).unwrap()
    };
    let mut old = create("");
    old.start(None, None, None).unwrap();
    old.step(None).unwrap();
    let saved = old.export_snapshot().unwrap();
    let mut new = create(": Insert\n  ");
    let map = new
        .build_snapshot_migration(&old.export_release_baseline())
        .unwrap();
    let restored = new.restore_release_snapshot(&saved, Some(&map)).unwrap();
    assert!(restored
        .turn
        .outputs
        .iter()
        .any(|o| !o.is_main && o.payload.as_ref().is_some_and(|p| p.content() == "Chord")));
    assert_eq!(new.current_payload().unwrap().content(), "Market");
    new.step(None).unwrap();
    assert_eq!(new.current_payload().unwrap().content(), "Back");
}

#[test]
fn compatible_translation_only_edit_and_damaged_artifacts() {
    let (baseline, save) = save_second(": Before\n: Original\n  @en: First");
    let mut s = story(": Before\n: Original\n  @en: Revised");
    s.start(None, Some("en"), None).unwrap();
    let map = s.build_snapshot_migration(&baseline).unwrap();
    let damaged = map.replacen("TextStep", "OtherStep", 1);
    assert!(s.restore_release_snapshot(&save, Some(&damaged)).is_err());
    assert!(s
        .build_snapshot_migration(&baseline.replacen("TextStep", "OtherStep", 1))
        .is_err());
    s.restore_release_snapshot(&save, Some(&map)).unwrap();
    assert_eq!(s.current_payload().unwrap().content(), "Revised");
}

#[test]
fn waiting_clock_keeps_the_cue_and_the_previous_display() {
    let source = "#.clock()\n: before\n: cue .at(3)\n: after";
    let (baseline, save) = save_second(source);
    let mut new = story(&format!(": New\n{source}"));
    let map = new.build_snapshot_migration(&baseline).unwrap();
    let restored = new.restore_release_snapshot(&save, Some(&map)).unwrap();
    assert!(restored.turn.outputs.iter().any(|event| event
        .payload
        .as_ref()
        .is_some_and(|p| p.content() == "before")));
    let id = new.current_session_id().to_owned();
    new.update_clocks(3., None, &id).unwrap();
    assert_eq!(new.current_payload().unwrap().content(), "cue");
}

#[test]
fn nested_conditional_paths_require_the_same_guards_and_no_pending_evaluation() {
    let mut s = story("#if true\n  : Inside\n: Outside");
    s.start(None, None, None).unwrap();
    let save = s.export_snapshot().unwrap();
    let baseline = s.export_release_baseline();
    for guard in ["true", "false"] {
        let mut new = story(&format!(
            ": New\n#if {guard}\n  : New\n  : Inside\n: Outside"
        ));
        let map = new.build_snapshot_migration(&baseline).unwrap();
        let result = new.restore_release_snapshot(&save, Some(&map));
        if guard == "true" {
            result.unwrap();
            assert_eq!(new.current_payload().unwrap().content(), "Inside");
            new.step(None).unwrap();
            assert_eq!(new.current_payload().unwrap().content(), "Outside");
        } else {
            assert!(result.is_err());
        }
    }
    let mut old = story("#if permit\n  : Inside");
    old.start(None, None, None).unwrap();
    let save = old.export_snapshot().unwrap();
    let mut new = story(": New\n#if permit\n  : Inside");
    let map = new
        .build_snapshot_migration(&old.export_release_baseline())
        .unwrap();
    assert!(new
        .restore_release_snapshot(&save, Some(&map))
        .unwrap_err()
        .message
        .contains("evaluation"));
    assert!(
        !old.restore_release_snapshot(&save, None)
            .unwrap()
            .script_changed
    );
}

#[test]
fn repeated_lines_need_unchanged_context_and_exact_release_pair() {
    let (baseline, save) = save_second(": A\n: ...\n: ...\n: B");
    let mut new = story(": Extra\n: A\n: ...\n: ...\n: B");
    let map = new.build_snapshot_migration(&baseline).unwrap();
    let (_, unrelated) = save_second(": Another A\n: ...\n: ...\n: B");
    assert!(new
        .restore_release_snapshot(&unrelated, Some(&map))
        .is_err());
    new.restore_release_snapshot(&save, Some(&map)).unwrap();
    assert_eq!(new.current_payload().unwrap().line_number, 3);
    let mut ambiguous = story(": A\n: ...\n: B");
    let map = ambiguous.build_snapshot_migration(&baseline).unwrap();
    assert!(ambiguous
        .restore_release_snapshot(&save, Some(&map))
        .is_err());
}

#[test]
fn appended_menu_option_is_hidden_until_reentry() {
    let menu = "#choice.loop\n  * [Key]\n    : Got it\n  + [Letter]\n    : Read";
    let mut s = story(menu);
    s.start(None, None, None).unwrap();
    let mut new = story(&format!(": Insert\n{menu}\n  + [New]\n    : Added"));
    let map = new
        .build_snapshot_migration(&s.export_release_baseline())
        .unwrap();
    new.restore_release_snapshot(&s.export_snapshot().unwrap(), Some(&map))
        .unwrap();
    let options = &new.current_choice().unwrap().options;
    assert_eq!(options.len(), 2);
    let id = options[0].id.clone();
    new.submit_choice(&id, None).unwrap();
    new.step(None).unwrap();
    let options = &new.current_choice().unwrap().options;
    assert_eq!(options.len(), 3);
    assert!(options[0].is_consumed);
    assert_eq!(options[2].label(), "New");
}
