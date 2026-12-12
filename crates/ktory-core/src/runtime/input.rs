//! Input validation and session lifecycle.

use super::{
    ExecutionStatus, LaneId, OperationResult, PresentationToken, RuntimeError, Sequencer,
    TraceKind, TurnResult, ROOT,
};
use crate::ast::BlockId;
use crate::DiagnosticAction;

impl Sequencer {
    pub fn start(
        &mut self,
        entry: Option<&str>,
        primary_language: Option<&str>,
        secondary_language: Option<&str>,
    ) -> OperationResult {
        self.collect_turn(|session, turn| {
            session.reset_execution_lanes();
            session.run_lane_operation(ROOT, turn, 0, true, |session, lane, turn| {
                session.begin_session();
                session.language.reset(
                    session.script.default_lang.as_deref(),
                    primary_language,
                    secondary_language,
                );
                session.presentation_counter = 0;
                let block = match entry.filter(|entry| !entry.is_empty()) {
                    None => session
                        .script
                        .project_layout()
                        .map_or(BlockId(0), |project| project.entry()),
                    Some(entry) => session.find_section(entry, None).ok_or_else(|| {
                        RuntimeError::missing_section(
                            format!("Entry section '=== {entry} ===' not found in file."),
                            entry,
                            DiagnosticAction::Entry,
                        )
                    })?,
                };
                session[lane].flow = super::LaneFlow::new(block);
                session.advance(lane, turn)
            })
        })
    }

    pub(super) fn begin_session(&mut self) {
        self.session_counter += 1;
        self.session_id = format!(
            "{:016x}{:016x}",
            self.session_namespace, self.session_counter
        );
    }

    pub fn invalidate_session(&mut self) -> OperationResult {
        self.invalidate_session_core();
        Ok(TurnResult::default())
    }

    pub(super) fn invalidate_session_core(&mut self) {
        self.reset_execution_lanes();
        self.session_id.clear();
        self[ROOT].status = ExecutionStatus::Completed;
    }

    pub fn step(&mut self, presentation_id: Option<i64>) -> OperationResult {
        self.execute_input("Step", presentation_id, None, Self::step_core)
    }

    pub fn step_with_token(&mut self, token: &PresentationToken) -> OperationResult {
        self.execute_input("Step", None, Some(token), Self::step_core)
    }

    fn step_core(&mut self, lane: LaneId, turn: &mut TurnResult) -> Result<(), RuntimeError> {
        match self[lane].status {
            ExecutionStatus::AwaitingChoice => Err(RuntimeError::control_flow(
                "Cannot advance with Step() while awaiting choice selection. SubmitChoice must be used.",
            )),
            ExecutionStatus::SuspendedAtBeat | ExecutionStatus::Ready => self.advance(lane, turn),
            _ => Ok(()),
        }
    }

    pub fn submit_choice(&mut self, choice: &str, presentation_id: Option<i64>) -> OperationResult {
        self.execute_input(
            "SubmitChoice",
            presentation_id,
            None,
            |session, lane, turn| session.submit_choice_core(lane, choice, turn),
        )
    }

    pub fn submit_choice_with_token(
        &mut self,
        choice: &str,
        token: &PresentationToken,
    ) -> OperationResult {
        self.execute_input("SubmitChoice", None, Some(token), |session, lane, turn| {
            session.submit_choice_core(lane, choice, turn)
        })
    }

    pub fn break_loop(&mut self, presentation_id: Option<i64>) -> OperationResult {
        self.execute_input("Break", presentation_id, None, Self::break_core)
    }

    pub fn break_loop_with_token(&mut self, token: &PresentationToken) -> OperationResult {
        self.execute_input("Break", None, Some(token), Self::break_core)
    }

    fn execute_input(
        &mut self,
        operation: &str,
        presentation_id: Option<i64>,
        token: Option<&PresentationToken>,
        action: impl FnOnce(&mut Self, LaneId, &mut TurnResult) -> Result<(), RuntimeError>,
    ) -> OperationResult {
        self.collect_turn(|session, turn| {
            if let Some(token) = token {
                if session.pending_evaluation.is_some()
                    || !session.matches_current_presentation(token)
                {
                    session.ignore_input(turn, operation, token);
                    return Ok(());
                }
            } else if session.pending_evaluation.is_some()
                || presentation_id.is_some_and(|id| {
                    !session.is_active_presentation() || id != session[ROOT].presentation_id
                })
            {
                let expected =
                    session.token_for(presentation_id.unwrap_or(session[ROOT].presentation_id));
                session.ignore_input(turn, operation, &expected);
                return Ok(());
            }
            session.run_lane_operation(ROOT, turn, 0, false, action)
        })
    }

    pub(super) fn ignore_input(
        &self,
        turn: &mut TurnResult,
        operation: &str,
        token: &PresentationToken,
    ) {
        let current = self.current_presentation_token();
        let status = self.status();
        self.trace(ROOT, turn, TraceKind::InputIgnored, format!(
            "Ignored {operation} for presentation {token}; current presentation is {current} ({status:?})."
        ), None);
    }

    pub(super) fn accept_language_input(&self, token: &PresentationToken) -> bool {
        !token.session_id().is_empty()
            && token.session_id() == self.session_id
            && self.status() != ExecutionStatus::Error
    }
}
