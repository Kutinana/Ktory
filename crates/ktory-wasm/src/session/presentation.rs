use super::Deliveries;
use ktory_bridge::{optional, token};
use ktory_core::{
    dotnet::format_f64,
    json::Json,
    runtime::{
        AutoAdvanceSource, DisplayLifetimeController, ExecutionStatus, LanguageRefreshChange,
        MultiTrackPresentationController, PresentationDeliveryKind, PresentationOperationResult,
        PresentationPhase, PresentationResult, PresentationToken, Sequencer, StoryOutput,
        StoryOutputKind,
    },
    Script,
};

const MAIN: &str = "root";

struct Display {
    lane_id: String,
    lifetime: DisplayLifetimeController,
}

#[derive(Default)]
pub(super) struct Displays {
    lifetimes: Vec<Display>,
    events: Vec<Json>,
}

impl Displays {
    pub(super) fn project(
        &mut self,
        json: &mut Json,
        policy: &MultiTrackPresentationController,
        seq: &Sequencer,
    ) {
        if let Json::Object(fields) = json {
            fields.extend([
                ("timing".into(), project_timing(policy, seq)),
                (
                    "presentationEvents".into(),
                    Json::Array(std::mem::take(&mut self.events)),
                ),
                (
                    "hasPendingDisplayLifetime".into(),
                    (!self.lifetimes.is_empty()).into(),
                ),
            ]);
        }
    }

    pub(super) fn release(&mut self, token: &PresentationToken) {
        self.lifetimes
            .retain(|display| display.lifetime.token() != token);
    }

    pub(super) fn consume_outputs(&mut self, script: &Script, outputs: &[StoryOutput]) {
        for output in outputs {
            match output.kind {
                StoryOutputKind::Content | StoryOutputKind::SnapshotRestored => {
                    self.lifetimes
                        .retain(|display| display.lane_id != output.track_id);
                    if let Some(payload) = &output.payload {
                        let mut lifetime = DisplayLifetimeController::default();
                        let result = lifetime.show(script, payload, &output.token);
                        deliver_hide(&mut self.events, &output.track_id, result);
                        if lifetime.duration_seconds().is_some() && !lifetime.is_hidden() {
                            self.lifetimes.push(Display {
                                lane_id: output.track_id.clone(),
                                lifetime,
                            });
                        }
                    }
                }
                StoryOutputKind::LanguageRefresh => {
                    if output.language_change == LanguageRefreshChange::PrimaryChanged {
                        self.finish_printing(&output.token);
                    }
                }
                StoryOutputKind::TrackEnded | StoryOutputKind::SessionEnded => {}
            }
        }
    }

    pub(super) fn finish_printing(&mut self, token: &PresentationToken) {
        let Some(index) = self
            .lifetimes
            .iter()
            .position(|display| display.lifetime.token() == token)
        else {
            return;
        };
        let display = &mut self.lifetimes[index];
        let result = display.lifetime.notify_printing_finished(token);
        deliver_hide(&mut self.events, &display.lane_id, result);
        if display.lifetime.is_hidden() {
            self.lifetimes.remove(index);
        }
    }

    fn tick(&mut self, delta: f64) -> Result<(), String> {
        for display in &mut self.lifetimes {
            let result = display
                .lifetime
                .update(delta)
                .map_err(|error| error.error.message)?;
            deliver_hide(&mut self.events, &display.lane_id, result);
        }
        self.lifetimes
            .retain(|display| !display.lifetime.is_hidden());
        Ok(())
    }
}

fn event(kind: &str, lane_id: &str, presentation: &PresentationToken) -> Json {
    Json::object([
        ("kind", kind.into()),
        ("laneId", lane_id.into()),
        ("token", token(presentation)),
    ])
}

fn deliver_hide(events: &mut Vec<Json>, lane_id: &str, result: PresentationResult) {
    for delivery in result.deliveries {
        if matches!(delivery.kind, PresentationDeliveryKind::HideRequested) {
            events.push(event("hide", lane_id, &delivery.token));
        }
    }
}

impl Deliveries {
    pub(super) fn tick(
        &mut self,
        policy: &mut MultiTrackPresentationController,
        seq: &mut Sequencer,
        delta: f64,
        session_id: &str,
        sources: Option<&[(String, Option<f64>)]>,
    ) -> Result<(), String> {
        if !delta.is_finite() || delta < 0.0 {
            return Err("Tick requires a finite, non-negative delta.".into());
        }
        if session_id != seq.current_session_id() {
            return self
                .consume_result(seq.update_clocks(delta, sources, session_id), seq.script());
        }

        // A display or beat created by this tick does not receive its delta.
        self.displays.tick(delta)?;
        if sources.is_none_or(<[_]>::is_empty) && policy.try_tick_idle_main(seq, delta) {
            return Ok(());
        }
        let old_main = seq.current_presentation_token();
        if !matches!(
            seq.status(),
            ExecutionStatus::Completed | ExecutionStatus::Error
        ) {
            self.consume_result(seq.update_clocks(delta, sources, session_id), seq.script())?;
            self.prepare(policy, seq)?;
        }
        let result = if policy
            .get_controller(MAIN)
            .is_some_and(|main| main.current_presentation_token() == &old_main)
        {
            policy.update_presentation(seq, delta, &old_main)
        } else {
            policy.synchronize(seq)
        };
        self.consume_policy(result, seq.script())
    }

    pub(super) fn prepare(
        &mut self,
        policy: &mut MultiTrackPresentationController,
        seq: &mut Sequencer,
    ) -> Result<(), String> {
        let result = policy.prepare_current_presentation(seq);
        self.consume_policy(result, seq.script())
    }

    pub(super) fn consume_policy(
        &mut self,
        result: PresentationOperationResult,
        script: &Script,
    ) -> Result<(), String> {
        match result {
            Ok(result) => self.deliver_policy(result, script),
            Err(error) => {
                if let Some(result) = error.presentation {
                    self.deliver_policy(result, script);
                }
                if let Some(turn) = error.turn {
                    self.consume(turn, script);
                }
                return Err(error.error.message);
            }
        }
        Ok(())
    }

    fn deliver_policy(&mut self, result: PresentationResult, script: &Script) {
        for delivery in result.deliveries {
            match delivery.kind {
                PresentationDeliveryKind::TurnCompleted(turn) => self.consume(*turn, script),
                PresentationDeliveryKind::FastForwardRequested(_) => {
                    self.displays
                        .events
                        .push(event("fastForward", MAIN, &delivery.token));
                    self.displays.finish_printing(&delivery.token);
                }
                _ => {}
            }
        }
    }
}

fn project_timing(policy: &MultiTrackPresentationController, seq: &Sequencer) -> Json {
    let main = policy.get_controller(MAIN).filter(|main| {
        matches!(
            seq.status(),
            ExecutionStatus::AwaitingChoice | ExecutionStatus::SuspendedAtBeat
        ) && main.current_presentation_token().presentation_id == seq.current_presentation_id()
            && main.current_presentation_token().session_id() == seq.current_session_id()
    });
    optional(main, |main| {
        let phase = match main.phase() {
            PresentationPhase::Idle => "idle",
            PresentationPhase::Printing => "printing",
            PresentationPhase::Holding => "holding",
            PresentationPhase::Completed => "completed",
        };
        let source = match main.auto_advance_source() {
            AutoAdvanceSource::None => "none",
            AutoAdvanceSource::Directive => "directive",
            AutoAdvanceSource::AutoRegion => "autoRegion",
            AutoAdvanceSource::Next => "next",
        };
        let lock = main.fast_forward_lock_remaining();
        let hold = main.minimum_hold_remaining();
        let auto = main.auto_advance_on_hold_end();
        let auto_remaining = if auto {
            main.auto_advance_remaining().max(hold)
        } else {
            0.0
        };
        let number = |value: f64| Json::Number(format_f64(value.min(f64::MAX)));
        Json::object([
            ("phase", phase.into()),
            ("canClick", main.can_handle_user_click(seq).into()),
            (
                "fastForwardLockRemaining",
                optional(lock.is_finite().then_some(lock), number),
            ),
            ("minimumHoldRemaining", number(hold)),
            ("autoAdvance", auto.into()),
            ("autoAdvanceRemaining", number(auto_remaining)),
            ("autoAdvanceSource", source.into()),
            ("usesEstimatedWait", main.uses_estimated_wait().into()),
        ])
    })
}
