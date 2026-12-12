use super::{
    validate_delta, ExecutionStatus, PresentationController, PresentationDeliveryKind,
    PresentationError, PresentationOperationResult, PresentationPhase, PresentationResult,
    PresentationToken, Sequencer,
};
use std::collections::VecDeque;

/// Optional host timing for a Main directive, in seconds (automatic delay, minimum delay).
pub type DirectiveTiming = fn(&crate::Script, &super::TextPayload) -> (f64, f64);

/// Synchronizes lane policies, ticks built-in clocks, and drains requests in FIFO order.
pub struct MultiTrackPresentationController {
    controllers: Vec<(String, PresentationController)>,
    pending: VecDeque<PresentationToken>,
    session_id: String,
    awaiting_evaluation: bool,
    pub max_advances_per_batch: i32,
    pub directive_timing: Option<DirectiveTiming>,
}

impl Default for MultiTrackPresentationController {
    fn default() -> Self {
        Self {
            controllers: Vec::new(),
            pending: VecDeque::new(),
            session_id: String::new(),
            awaiting_evaluation: false,
            max_advances_per_batch: 64,
            directive_timing: None,
        }
    }
}

impl MultiTrackPresentationController {
    pub fn get_controller(&self, lane_id: &str) -> Option<&PresentationController> {
        self.controllers
            .iter()
            .find(|(id, _)| id == lane_id)
            .map(|(_, controller)| controller)
    }

    pub fn has_deferred_advance(&self) -> bool {
        !self.awaiting_evaluation && !self.pending.is_empty()
    }

    pub fn synchronize(&mut self, session: &mut Sequencer) -> PresentationOperationResult {
        let result = self.prepare_current_presentation(session)?;
        self.drain(session, result)
    }

    pub fn prepare_current_presentation(
        &mut self,
        session: &mut Sequencer,
    ) -> PresentationOperationResult {
        let mut result = PresentationResult::default();
        // A manual step may have invalidated a queued automatic advance.
        self.pending
            .retain(|token| session.matches_current_presentation(token));
        if self.synchronize_core(session, &mut result)? {
            Self::record_presentations(session, &mut result);
        }
        Ok(result)
    }

    /// Advance the common manual hold in place when no scheduler work or notification
    /// can become due. On false neither clock was touched; the caller runs a normal tick.
    pub fn try_tick_idle_main(&mut self, session: &mut Sequencer, delta: f64) -> bool {
        if self.has_deferred_advance()
            || session.active_lanes.as_slice() != [super::ROOT]
            || !session.ready_lanes.is_empty()
            || !session.clocks.active.is_empty()
            || session.status() != ExecutionStatus::SuspendedAtBeat
            || delta < 0.0
            || !(session.clocks.elapsed + delta).is_finite()
        {
            return false;
        }
        let Some(main) = self.controller_mut("root") else {
            return false;
        };
        if main.phase != PresentationPhase::Holding
            || main.auto_advance_on_hold_end
            || main.has_deferred_advance
            || !main.allow_click_interrupt_hold()
            || main.token.session_id() != session.current_session_id()
            || main.token.presentation_id != session.current_presentation_id()
        {
            return false;
        }
        session.clocks.elapsed += delta;
        main.elapse_hold(delta);
        true
    }

    pub fn update(&mut self, session: &mut Sequencer, delta: f64) -> PresentationOperationResult {
        validate_delta(delta)?;
        let mut result = PresentationResult::default();
        // Tick the presentations captured before clocks can change the active beat.
        let active = session.get_active_presentations();
        if !session.current_session_id().is_empty()
            && !matches!(
                session.status(),
                ExecutionStatus::Completed | ExecutionStatus::Error
            )
        {
            let token = session.current_presentation_token();
            let turn = session
                .update_clocks(delta, None, token.session_id())
                .map_err(|error| PresentationError::from_turn(*error, None))?;
            result.turn(&token, turn);
        }
        if self.synchronize_core(session, &mut result)? {
            Self::record_presentations(session, &mut result);
        }
        for presentation in active {
            if let Some(controller) = self.controller_mut(&presentation.lane_id) {
                let child = controller.update_with_token(session, delta, &presentation.token)?;
                self.collect(child, &mut result);
            }
        }
        self.drain(session, result)
    }

    pub fn update_presentation(
        &mut self,
        session: &mut Sequencer,
        delta: f64,
        token: &PresentationToken,
    ) -> PresentationOperationResult {
        validate_delta(delta)?;
        let mut result = PresentationResult::default();
        if let Some(controller) = self
            .controller_for_token(session, token)
            .filter(|controller| controller.current_presentation_token() == token)
        {
            let child = controller.update_with_token(session, delta, token)?;
            self.collect(child, &mut result);
            self.drain(session, result)
        } else {
            result.ignored(session, "UpdatePresentation", token);
            Ok(result)
        }
    }

    pub fn notify_printing_finished(
        &mut self,
        session: &mut Sequencer,
        token: &PresentationToken,
    ) -> PresentationOperationResult {
        let mut result = PresentationResult::default();
        let Some(controller) = self.controller_for_token(session, token) else {
            result.ignored(session, "NotifyPrintingFinished", token);
            return Ok(result);
        };
        let printing = controller.current_presentation_token() == token
            && controller.phase() == PresentationPhase::Printing;
        let child = controller.notify_printing_finished(session, Some(token))?;
        self.collect(child, &mut result);
        if printing {
            self.drain(session, result)
        } else {
            Ok(result)
        }
    }

    pub fn handle_user_click(
        &mut self,
        session: &mut Sequencer,
        token: &PresentationToken,
    ) -> PresentationOperationResult {
        let mut result = PresentationResult::default();
        let Some(controller) = self.controller_for_token(session, token) else {
            result.ignored(session, "HandleUserClick", token);
            return Ok(result);
        };
        if controller.current_presentation_token() == token
            && controller.can_handle_user_click(session)
        {
            let child = controller.handle_user_click(session, Some(token))?;
            self.collect(child, &mut result);
            self.drain(session, result)
        } else {
            Ok(result)
        }
    }

    /// A host advance request applies after printing, subject to the minimum hold.
    pub fn request_advance(
        &mut self,
        session: &mut Sequencer,
        token: &PresentationToken,
    ) -> PresentationOperationResult {
        let mut result = PresentationResult::default();
        let Some(controller) = self.controller_for_token(session, token) else {
            result.ignored(session, "RequestAdvance", token);
            return Ok(result);
        };
        if controller.current_presentation_token() == token
            && controller.phase() == PresentationPhase::Holding
            && controller.can_handle_user_click(session)
        {
            let child = controller.request_advance(session, Some(token))?;
            self.collect(child, &mut result);
            self.drain(session, result)
        } else {
            Ok(result)
        }
    }

    /// The actual primary display change determines the timing behavior.
    pub fn refresh_language(
        &mut self,
        session: &Sequencer,
        _secondary_only: bool,
        complete_printing: bool,
    ) -> PresentationResult {
        let mut result = PresentationResult::default();
        for presentation in session.get_active_presentations() {
            if let Some(controller) = self.controller_mut(&presentation.lane_id) {
                let child = controller.refresh_language(session, complete_printing);
                self.collect(child, &mut result);
            }
        }
        Self::record_presentations(session, &mut result);
        result
    }

    fn controller_mut(&mut self, lane_id: &str) -> Option<&mut PresentationController> {
        self.controllers
            .iter_mut()
            .find(|(id, _)| id == lane_id)
            .map(|(_, controller)| controller)
    }

    fn controller_for_token(
        &mut self,
        session: &Sequencer,
        token: &PresentationToken,
    ) -> Option<&mut PresentationController> {
        self.controller_mut(&session.get_presentation(token)?.lane_id)
    }

    fn synchronize_core(
        &mut self,
        session: &mut Sequencer,
        result: &mut PresentationResult,
    ) -> Result<bool, Box<PresentationError>> {
        self.awaiting_evaluation = session.status() == ExecutionStatus::WaitingForEvaluation;
        let mut changed = self.session_id != session.current_session_id();
        if changed {
            self.controllers.clear();
            self.pending.clear();
            self.session_id = session.current_session_id().to_owned();
        }
        let active = session.get_active_presentations();
        let previous_count = self.controllers.len();
        self.controllers.retain(|(id, _)| {
            active
                .iter()
                .any(|lane| lane.is_main && &lane.lane_id == id)
        });
        changed |= self.controllers.len() != previous_count;
        // Auxiliary lanes are driven exclusively by the sequencer.
        for presentation in active.into_iter().filter(|lane| lane.is_main) {
            let index = self
                .controllers
                .iter()
                .position(|(id, _)| *id == presentation.lane_id)
                .unwrap_or_else(|| {
                    let mut controller =
                        PresentationController::new(Some(presentation.lane_id.clone()));
                    controller.auto_step_sequencer = false;
                    self.controllers.push((presentation.lane_id, controller));
                    self.controllers.len() - 1
                });
            let controller = &mut self.controllers[index].1;
            if *controller.current_presentation_token() != presentation.token {
                changed = true;
                let child = controller.setup_with_timing(session, self.directive_timing)?;
                self.collect(child, result);
            }
        }
        Ok(changed)
    }

    fn collect(&mut self, child: PresentationResult, result: &mut PresentationResult) {
        for delivery in child.deliveries {
            if matches!(delivery.kind, PresentationDeliveryKind::AdvanceRequested)
                && !self.pending.contains(&delivery.token)
            {
                self.pending.push_back(delivery.token.clone());
            }
            result.deliveries.push(delivery);
        }
    }

    fn record_presentations(session: &Sequencer, result: &mut PresentationResult) {
        result.push(
            &session.current_presentation_token(),
            PresentationDeliveryKind::PresentationsChanged {
                status: session.status(),
                presentations: session.get_active_presentations(),
            },
        );
    }

    fn drain(
        &mut self,
        session: &mut Sequencer,
        mut result: PresentationResult,
    ) -> PresentationOperationResult {
        if self.max_advances_per_batch <= 0 {
            return Err(PresentationError::invalid_argument("MaxAdvancesPerBatch"));
        }
        self.awaiting_evaluation = session.status() == ExecutionStatus::WaitingForEvaluation;
        for _ in 0..self.max_advances_per_batch {
            // While an auxiliary evaluation is pending, Main stays active but
            // the sequencer cannot accept its queued advance yet.
            if self.awaiting_evaluation {
                break;
            }
            let Some(token) = self.pending.pop_front() else {
                break;
            };
            if !session.matches_current_presentation(&token) {
                continue;
            }
            match session.step_with_token(&token) {
                Ok(turn) => result.turn(&token, turn),
                Err(error) => return Err(PresentationError::from_turn(*error, Some(result))),
            }
            if let Err(mut error) = self.synchronize_core(session, &mut result) {
                error.presentation = Some(result);
                return Err(error);
            }
            Self::record_presentations(session, &mut result);
        }
        Ok(result)
    }
}
