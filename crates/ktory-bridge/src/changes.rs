use super::{array, auto_policy, clock, clock_gate, evaluation, optional, status_name, StateJson};
use ktory_core::{
    json::Json,
    runtime::{AutoPolicyData, ExecutionStatus},
    DomainRevisions, Sequencer,
};

#[derive(Clone, Copy, PartialEq)]
struct MainSnapshot {
    presentation_id: i64,
    status: ExecutionStatus,
    auto_policy: Option<AutoPolicyData>,
    requires_input: bool,
}

/// Cursor for one ordered consumer. Full observations remain available through
/// each host's existing API. Slots retain the ordering of the core projection.
#[derive(Default)]
pub struct StateChanges {
    revision: u32,
    session: String,
    visited: usize,
    revisions: DomainRevisions,
    reader: bool,
    status: Option<ExecutionStatus>,
    presentation_id: Option<i64>,
    main: Option<Option<MainSnapshot>>,
    requested_language: Option<Option<String>>,
    default_language: Option<Option<String>>,
    secondary_language: Option<Option<String>>,
    call_stack_depth: Option<usize>,
    auto_policy: Option<Option<AutoPolicyData>>,
    invalid: bool,
}

impl StateChanges {
    pub fn revision(&self) -> u32 {
        self.revision
    }

    pub fn needs_reset(&self, seq: &Sequencer, expected: Option<u32>) -> bool {
        self.invalid
            || self.revision == 0
            || self.revision == u32::MAX
            || self.session != seq.current_session_id()
            || self.visited > seq.visited_item_ids().len()
            || expected != Some(self.revision)
    }

    pub fn project(
        &mut self,
        seq: &mut Sequencer,
        reset: bool,
        reader: bool,
    ) -> Result<Json, String> {
        // An error after draining dirty slots requires the next observation to resynchronize.
        self.invalid = true;
        let updates = seq.take_retained_updates(reset);
        let revs = seq.domain_revisions();
        let shape = StateJson::new(seq.script());
        let mut changed: Vec<(String, Json)> = Vec::new();

        let mut next_status = self.status;
        if reset
            || revs.root_presentation != self.revisions.root_presentation
            || revs.pending_evaluations != self.revisions.pending_evaluations
        {
            let status = seq.status();
            if reset || self.status != Some(status) {
                changed.push(("status".into(), status_name(status).into()));
                next_status = Some(status);
            }
        }

        let mut next_session = None;
        if reset || revs.root_presentation != self.revisions.root_presentation {
            let session_id = seq.current_session_id();
            if reset || self.session != session_id {
                changed.push(("sessionId".into(), session_id.into()));
                next_session = Some(session_id.to_owned());
            }
        }

        let mut next_presentation_id = self.presentation_id;
        if reset || revs.root_presentation != self.revisions.root_presentation {
            let pid = seq.current_presentation_id();
            if reset || self.presentation_id != Some(pid) {
                changed.push(("presentationId".into(), pid.into()));
                next_presentation_id = Some(pid);
            }
        }

        if reset || revs.payload != self.revisions.payload {
            changed.push((
                "payload".into(),
                optional(seq.current_payload(), |v| shape.payload(v)),
            ));
        }

        if reset || revs.choice != self.revisions.choice {
            changed.push((
                "choice".into(),
                optional(seq.current_choice(), |v| shape.choice(v)),
            ));
        }

        let main_dirty = reset
            || revs.root_presentation != self.revisions.root_presentation
            || revs.payload != self.revisions.payload
            || revs.auto_policy != self.revisions.auto_policy;
        let main_meta = if main_dirty || !updates.is_empty() {
            seq.get_root_presentation_metadata()
        } else {
            None
        };
        let mut next_main = self.main;
        if main_dirty {
            let snap = main_meta.as_ref().map(|m| MainSnapshot {
                presentation_id: m.presentation_id,
                status: m.status,
                auto_policy: m.auto_policy,
                requires_input: m.requires_input,
            });
            if reset || self.main != Some(snap) || next_session.is_some() {
                changed.push((
                    "main".into(),
                    optional(main_meta.as_ref(), |v| {
                        Json::Object(StateJson::presentation_metadata_fields(v))
                    }),
                ));
                next_main = Some(snap);
            }
        }

        let mut next_requested_language = None;
        let mut next_default_language = None;
        let mut next_secondary_language = None;
        if reset || revs.language != self.revisions.language {
            let req = seq.requested_language();
            if reset || self.requested_language.as_ref().map(Option::as_deref) != Some(req) {
                changed.push(("requestedLanguage".into(), optional(req, Json::from)));
                next_requested_language = Some(req.map(str::to_owned));
            }
            let def = seq.default_language();
            if reset || self.default_language.as_ref().map(Option::as_deref) != Some(def) {
                changed.push(("defaultLanguage".into(), optional(def, Json::from)));
                next_default_language = Some(def.map(str::to_owned));
            }
            let sec = seq.secondary_language();
            if reset || self.secondary_language.as_ref().map(Option::as_deref) != Some(sec) {
                changed.push(("secondaryLanguage".into(), optional(sec, Json::from)));
                next_secondary_language = Some(sec.map(str::to_owned));
            }
        }

        if reset || revs.pending_evaluations != self.revisions.pending_evaluations {
            changed.push((
                "evaluationRequests".into(),
                array(seq.get_pending_evaluations(), evaluation),
            ));
        }

        let mut next_call_stack_depth = self.call_stack_depth;
        let mut next_auto_policy = self.auto_policy;
        if reader {
            let reader_reset = reset || !self.reader;
            if reader_reset || revs.pending_clock_gates != self.revisions.pending_clock_gates {
                changed.push((
                    "pendingClockGates".into(),
                    array(&seq.get_pending_clock_gates(), clock_gate),
                ));
            }
            if reader_reset || revs.clocks != self.revisions.clocks {
                changed.push(("clocks".into(), array(&seq.get_clocks(), clock)));
            }
            if reader_reset || revs.call_stack_depth != self.revisions.call_stack_depth {
                let depth = seq.call_stack_depth();
                if reader_reset || self.call_stack_depth != Some(depth) {
                    changed.push(("callStackDepth".into(), depth.into()));
                    next_call_stack_depth = Some(depth);
                }
            }
            if reader_reset || revs.auto_policy != self.revisions.auto_policy {
                let policy = seq.active_auto_policy();
                if reader_reset || self.auto_policy != Some(policy) {
                    changed.push(("autoPolicy".into(), optional(policy, auto_policy)));
                    next_auto_policy = Some(policy);
                }
            }
        }

        let slots = updates
            .iter()
            .map(|(slot, value)| {
                let value = optional(value.as_ref(), |v| {
                    if main_meta.as_ref().is_some_and(|m| {
                        v.token.session_id() == m.session_id
                            && v.token.presentation_id == m.presentation_id
                    }) {
                        Json::Bool(true)
                    } else {
                        shape.presentation(v)
                    }
                });
                Json::Array(vec![(*slot).into(), value])
            })
            .collect();
        let visited = seq.visited_item_ids();
        let append_from = if reset { 0 } else { self.visited };
        let appended = array(&visited[append_from..], |id| id.as_str().into());
        shape.finish(Json::Null)?;

        if reset {
            self.session = seq.current_session_id().into();
            if !reader {
                next_call_stack_depth = None;
                next_auto_policy = None;
            }
        } else if let Some(session) = next_session {
            self.session = session;
        }
        self.revisions = revs;
        self.reader = reader;
        self.status = next_status;
        self.presentation_id = next_presentation_id;
        self.main = next_main;
        if let Some(req) = next_requested_language {
            self.requested_language = Some(req);
        }
        if let Some(def) = next_default_language {
            self.default_language = Some(def);
        }
        if let Some(sec) = next_secondary_language {
            self.secondary_language = Some(sec);
        }
        self.call_stack_depth = next_call_stack_depth;
        self.auto_policy = next_auto_policy;
        self.visited = visited.len();
        self.revision = self.revision.checked_add(1).unwrap_or(1);
        self.invalid = false;
        Ok(Json::object([
            ("revision", self.revision.into()),
            ("reset", reset.into()),
            ("fields", Json::Object(changed)),
            ("visitedAdded", appended),
            ("slots", Json::Array(slots)),
        ]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ktory_core::runtime::{
        MultiTrackPresentationController, PresentationToken, UnknownConditionMode,
    };

    /// Reference implementation of the pre-revision full-projection algorithm.
    #[derive(Default)]
    struct BaselineStateChanges {
        revision: u32,
        session: String,
        visited: usize,
        fields: Vec<Json>,
        invalid: bool,
    }

    impl BaselineStateChanges {
        fn project(
            &mut self,
            seq: &mut Sequencer,
            reset: bool,
            reader: bool,
        ) -> Result<Json, String> {
            self.invalid = true;
            let updates = seq.take_retained_updates(reset);
            let shape = StateJson::new(seq.script());
            let main = seq.get_lane_presentation("root");
            let mut fields = vec![
                ("status", status_name(seq.status()).into()),
                ("sessionId", seq.current_session_id().into()),
                ("presentationId", seq.current_presentation_id().into()),
                (
                    "payload",
                    optional(seq.current_payload(), |v| shape.payload(v)),
                ),
                (
                    "choice",
                    optional(seq.current_choice(), |v| shape.choice(v)),
                ),
                (
                    "main",
                    optional(main.as_ref(), |v| {
                        Json::Object(StateJson::presentation_fields(v))
                    }),
                ),
                (
                    "requestedLanguage",
                    optional(seq.requested_language(), Json::from),
                ),
                (
                    "defaultLanguage",
                    optional(seq.default_language(), Json::from),
                ),
                (
                    "secondaryLanguage",
                    optional(seq.secondary_language(), Json::from),
                ),
                (
                    "evaluationRequests",
                    array(seq.get_pending_evaluations(), evaluation),
                ),
            ];
            if reader {
                fields.extend([
                    (
                        "pendingClockGates",
                        array(&seq.get_pending_clock_gates(), clock_gate),
                    ),
                    ("clocks", array(&seq.get_clocks(), clock)),
                    ("callStackDepth", seq.call_stack_depth().into()),
                    (
                        "autoPolicy",
                        optional(seq.active_auto_policy(), auto_policy),
                    ),
                ]);
            }
            let slots = updates
                .iter()
                .map(|(slot, value)| {
                    let value = optional(value.as_ref(), |v| {
                        if main.as_ref().is_some_and(|m| m.token == v.token) {
                            Json::Bool(true)
                        } else {
                            shape.presentation(v)
                        }
                    });
                    Json::Array(vec![(*slot).into(), value])
                })
                .collect();
            let visited = seq.visited_item_ids();
            let append_from = if reset { 0 } else { self.visited };
            let appended = array(&visited[append_from..], |id| id.as_str().into());
            shape.finish(Json::Null)?;
            if reset {
                self.fields.clear();
                self.session = seq.current_session_id().into();
            }
            let mut changed = Vec::new();
            for (i, (key, value)) in fields.into_iter().enumerate() {
                if let Some(old) = self.fields.get_mut(i) {
                    if *old == value {
                        continue;
                    }
                    *old = value.clone();
                } else {
                    self.fields.push(value.clone());
                }
                changed.push((key.into(), value));
            }
            self.visited = visited.len();
            self.revision = self.revision.checked_add(1).unwrap_or(1);
            self.invalid = false;
            Ok(Json::object([
                ("revision", self.revision.into()),
                ("reset", reset.into()),
                ("fields", Json::Object(changed)),
                ("visitedAdded", appended),
                ("slots", Json::Array(slots)),
            ]))
        }
    }

    fn assert_matches_baseline(
        seq_new: &mut Sequencer,
        seq_base: &mut Sequencer,
        changes: &mut StateChanges,
        baseline: &mut BaselineStateChanges,
        reader: bool,
        label: &str,
    ) {
        let reset = changes.needs_reset(seq_new, Some(changes.revision()));
        let actual = changes.project(seq_new, reset, reader).unwrap();
        let expected = baseline.project(seq_base, reset, reader).unwrap();
        assert_eq!(
            actual, expected,
            "projection mismatch at step '{label}' (reader={reader})"
        );
    }

    #[test]
    fn differential_projection_matches_baseline_across_full_lifecycle() {
        let source = "\
@defaultLang: en
#.clock(name=timer).clock(name=bgm, source=music.position)
: Opening line
  @ja: 開始行
=> SubSection
#choice
  * [Pick A]
    [@ja: 選択A]
    #if flag_a
      : Flag A was true
        @ja: フラグAは真
    : After condition
  + [Pick B]
    : Branch B
: Waiting on timer .at(1.0, clock=timer)
: Waiting on music .at(5.0, clock=bgm)
#.resetClock(bgm)
: Final line
-> end

=== SubSection ===
  #AUTO .wait(seconds=1.0)
  : Inside call
    @ja: 呼び出し中
  #AUTO_END
  -> return
";

        for reader in [true, false] {
            let mut seq_new = Sequencer::from_source(source).unwrap();
            let mut seq_base = Sequencer::from_source(source).unwrap();
            seq_new.condition_mode = UnknownConditionMode::AskHost;
            seq_base.condition_mode = UnknownConditionMode::AskHost;

            let mut changes = StateChanges::default();
            let mut baseline = BaselineStateChanges::default();

            // 1. Start
            seq_new.start(None, Some("en"), None).unwrap();
            seq_base.start(None, Some("en"), None).unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "start",
            );

            // 2. No-op clock update (0.0 delta, no samples)
            let sid = seq_new.current_session_id().to_owned();
            seq_new.update_clocks(0.0, None, &sid).unwrap();
            seq_base.update_clocks(0.0, None, &sid).unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "noop_clock",
            );

            // 3. Language changes (primary, secondary, clear primary)
            seq_new.set_language(Some("ja")).unwrap();
            seq_base.set_language(Some("ja")).unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "set_lang_ja",
            );

            seq_new.set_secondary_language(Some("en")).unwrap();
            seq_base.set_secondary_language(Some("en")).unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "set_secondary_en",
            );

            seq_new.set_language(None).unwrap();
            seq_base.set_language(None).unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "clear_primary_lang",
            );

            // 4. Step into SubSection (call_stack_depth 0 -> 1, auto_policy None -> Some)
            seq_new.step(None).unwrap();
            seq_base.step(None).unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "step_into_subsection",
            );

            // 5. Step out of SubSection into Choice (call_stack_depth 1 -> 0, auto_policy Some -> None, choice None -> Some)
            seq_new.step(None).unwrap();
            seq_base.step(None).unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "step_to_choice",
            );

            // 6. Refresh choice language
            seq_new.set_language(Some("ja")).unwrap();
            seq_base.set_language(Some("ja")).unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "choice_lang_ja",
            );

            // 7. Submit choice -> triggers evaluation request for flag_a
            let option_id = seq_new.current_choice().unwrap().options[0].id.clone();
            let token = PresentationToken {
                session_id: Some(sid.clone()),
                presentation_id: seq_new.current_presentation_id(),
            };
            seq_new
                .submit_choice_with_token(&option_id, &token)
                .unwrap();
            seq_base
                .submit_choice_with_token(&option_id, &token)
                .unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "submit_choice_eval_request",
            );

            // 8. Provide evaluation answer
            let req_id = seq_new.get_pending_evaluations()[0].request_id;
            seq_new
                .provide_evaluations(&sid, Some(&[(req_id, true)]))
                .unwrap();
            seq_base
                .provide_evaluations(&sid, Some(&[(req_id, true)]))
                .unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "provide_evaluations",
            );

            // 9. Export snapshot, step forward, then restore snapshot
            #[cfg(feature = "stage")]
            let saved = seq_new.export_snapshot().unwrap();

            seq_new.step(None).unwrap();
            seq_base.step(None).unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "after_condition",
            );

            // 10. Step to timer clock gate
            seq_new.step(None).unwrap();
            seq_base.step(None).unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "wait_for_timer_gate",
            );

            // 11. Partial clock tick (timer advances from 0.0 to 0.5, gate still pending)
            seq_new.update_clocks(0.5, None, &sid).unwrap();
            seq_base.update_clocks(0.5, None, &sid).unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "timer_tick_partial",
            );

            // 12. Release timer gate
            seq_new.update_clocks(0.6, None, &sid).unwrap();
            seq_base.update_clocks(0.6, None, &sid).unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "timer_gate_released",
            );

            // 13. Step to external music clock gate
            seq_new.step(None).unwrap();
            seq_base.step(None).unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "wait_for_bgm_gate",
            );

            // 14. Publish external clock position (still below gate)
            seq_new
                .publish_clock_position("music.position", 2.0, &sid)
                .unwrap();
            seq_base
                .publish_clock_position("music.position", 2.0, &sid)
                .unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "bgm_partial",
            );

            // 15. Publish duplicate external clock position (no change!)
            seq_new
                .publish_clock_position("music.position", 2.0, &sid)
                .unwrap();
            seq_base
                .publish_clock_position("music.position", 2.0, &sid)
                .unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "bgm_duplicate",
            );

            // 16. Release external clock gate
            seq_new
                .publish_clock_position("music.position", 5.5, &sid)
                .unwrap();
            seq_base
                .publish_clock_position("music.position", 5.5, &sid)
                .unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "bgm_gate_released",
            );

            // 17. Step through resetClock and to Final line
            seq_new.step(None).unwrap();
            seq_base.step(None).unwrap();
            assert_matches_baseline(
                &mut seq_new,
                &mut seq_base,
                &mut changes,
                &mut baseline,
                reader,
                "reset_clock_and_final",
            );

            // 18. Restore snapshot (triggers reset with new session id)
            #[cfg(feature = "stage")]
            {
                seq_new.restore_snapshot(&saved).unwrap();
                seq_base.restore_snapshot(&saved).unwrap();
                assert_matches_baseline(
                    &mut seq_new,
                    &mut seq_base,
                    &mut changes,
                    &mut baseline,
                    reader,
                    "restore_snapshot",
                );
            }
        }
    }

    #[test]
    fn noop_tick_emits_empty_fields_and_preserves_clock_revisions() {
        let mut seq = Sequencer::from_source(": First line\n: Second line").unwrap();
        let mut policy = MultiTrackPresentationController::default();
        seq.start(None, None, None).unwrap();
        policy.prepare_current_presentation(&mut seq).unwrap();
        let token = seq.current_presentation_token();
        policy.notify_printing_finished(&mut seq, &token).unwrap();

        let mut changes = StateChanges::default();
        let initial = changes.project(&mut seq, true, true).unwrap();
        assert!(initial.get("fields").is_some());

        let revs_before = seq.domain_revisions();
        assert!(policy.try_tick_idle_main(&mut seq, 0.016));
        let revs_after = seq.domain_revisions();
        assert_eq!(revs_before, revs_after);
        assert_eq!(revs_before.clocks, revs_after.clocks);
        assert_eq!(
            revs_before.pending_clock_gates,
            revs_after.pending_clock_gates
        );

        let delta = changes.project(&mut seq, false, true).unwrap();
        assert_eq!(delta.get("fields"), Some(&Json::Object(vec![])));
        assert_eq!(delta.get("slots"), Some(&Json::Array(vec![])));
        assert_eq!(delta.get("visitedAdded"), Some(&Json::Array(vec![])));

        // Calling update_clocks with no active clocks also leaves clock revisions unchanged.
        let sid = seq.current_session_id().to_owned();
        seq.update_clocks(0.016, None, &sid).unwrap();
        assert_eq!(seq.domain_revisions().clocks, revs_before.clocks);
        assert_eq!(
            seq.domain_revisions().pending_clock_gates,
            revs_before.pending_clock_gates
        );
        let delta2 = changes.project(&mut seq, false, true).unwrap();
        assert_eq!(delta2.get("fields"), Some(&Json::Object(vec![])));
    }

    #[test]
    #[ignore = "run manually with --release -- --ignored --nocapture"]
    fn benchmark_1000_consecutive_ticks_vs_baseline() {
        let source = "\
@defaultLang: en
@speaker keeper: en=\"Keeper\" | zh=\"守塔人\"
keeper: <.wait(0.2)>The lighthouse lamp turns slowly across the dark sea. .bgm(sea, volume=0.8)
  @zh: <.wait(0.2)>灯塔的灯光缓缓扫过漆黑的海面。
: Next beat
";
        let mut seq_new = Sequencer::from_source(source).unwrap();
        let mut seq_base = Sequencer::from_source(source).unwrap();
        let mut policy_new = MultiTrackPresentationController::default();
        let mut policy_base = MultiTrackPresentationController::default();
        seq_new.start(None, Some("en"), Some("zh")).unwrap();
        seq_base.start(None, Some("en"), Some("zh")).unwrap();
        policy_new
            .prepare_current_presentation(&mut seq_new)
            .unwrap();
        policy_base
            .prepare_current_presentation(&mut seq_base)
            .unwrap();
        let tok_new = seq_new.current_presentation_token();
        let tok_base = seq_base.current_presentation_token();
        policy_new
            .notify_printing_finished(&mut seq_new, &tok_new)
            .unwrap();
        policy_base
            .notify_printing_finished(&mut seq_base, &tok_base)
            .unwrap();

        let mut changes = StateChanges::default();
        let mut baseline = BaselineStateChanges::default();
        changes.project(&mut seq_new, true, true).unwrap();
        baseline.project(&mut seq_base, true, true).unwrap();

        const TICKS: usize = 1000;
        let t0 = std::time::Instant::now();
        for _ in 0..TICKS {
            assert!(policy_base.try_tick_idle_main(&mut seq_base, 0.016));
            let _ = std::hint::black_box(baseline.project(&mut seq_base, false, true).unwrap());
        }
        let base_elapsed = t0.elapsed();

        let t1 = std::time::Instant::now();
        for _ in 0..TICKS {
            assert!(policy_new.try_tick_idle_main(&mut seq_new, 0.016));
            let _ = std::hint::black_box(changes.project(&mut seq_new, false, true).unwrap());
        }
        let new_elapsed = t1.elapsed();

        eprintln!(
            "Rust 1,000 idle ticks (reader=true): baseline={:?}, optimized={:?}, speedup={:.2}x",
            base_elapsed,
            new_elapsed,
            base_elapsed.as_secs_f64() / new_elapsed.as_secs_f64()
        );
        assert!(new_elapsed < base_elapsed);
    }
}
