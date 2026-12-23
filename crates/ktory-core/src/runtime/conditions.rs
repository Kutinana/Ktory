use super::flow::AdvanceContinuation;
use super::{
    ExecutionStatus, LaneId, OperationResult, PresentationToken, Sequencer, TraceKind, TurnResult,
};
use crate::ast::{get_ci, set_ci, Script, StepId};
use crate::dotnet::eq_ci;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum UnknownConditionMode {
    #[default]
    AskHost,
    TreatUnknownAsTrue,
    TreatUnknownAsFalse,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationRequest {
    pub request_id: i64,
    pub session_id: String,
    pub expression: String,
    pub line_number: u32,
    pub column_number: u32,
}

pub(super) struct ConditionExpression {
    pub(super) expression: String,
    pub(super) line_number: u32,
    pub(super) column_number: u32,
}

pub(super) struct PendingEvaluation {
    pub(super) lane: LaneId,
    pub(super) requests: Vec<EvaluationRequest>,
    pub(super) continuation: AdvanceContinuation,
    pub(super) batch_instructions: i64,
    pub(super) starting_session: bool,
    pub(super) previous_status: ExecutionStatus,
}

impl PendingEvaluation {
    fn answers(&self, answers: &[(i64, bool)]) -> Option<Vec<bool>> {
        if answers.len() != self.requests.len() {
            return None;
        }
        let answers: HashMap<_, _> = answers.iter().copied().collect();
        self.requests
            .iter()
            .map(|request| answers.get(&request.request_id).copied())
            .collect()
    }
}

#[derive(Default)]
pub(super) struct Conditions {
    variables: Vec<(String, bool)>,
    pub(super) evaluation_counter: i64,
}

impl Conditions {
    pub(super) fn reset_evaluation_counter(&mut self) {
        self.evaluation_counter = 0;
    }

    fn evaluate_known(&self, expression: &str) -> Option<bool> {
        let expression = expression.trim();
        if expression.is_empty() || eq_ci(expression, "true") || expression == "1" {
            return Some(true);
        }
        if eq_ci(expression, "false") || expression == "0" {
            return Some(false);
        }
        if let Some(value) = get_ci(&self.variables, expression) {
            return Some(*value);
        }
        if expression
            .get(..4)
            .is_some_and(|prefix| eq_ci(prefix, "not "))
        {
            return get_ci(&self.variables, expression[4..].trim()).map(|value| !value);
        }
        None
    }
}

pub(super) fn evaluation_branches(script: &Script, step: StepId) -> Vec<(StepId, usize)> {
    fn collect(script: &Script, group: StepId, choice: bool, out: &mut Vec<(StepId, usize)>) {
        for (index, branch) in script[group].conditional_branches().iter().enumerate() {
            out.push((group, index));
            if choice {
                for &child in &branch.steps {
                    collect(script, child, true, out);
                }
            }
        }
    }

    let mut branches = Vec::new();
    let groups = script[step].container_conditions();
    if groups.is_empty() {
        collect(script, step, false, &mut branches);
    } else {
        for &group in groups {
            collect(script, group, true, &mut branches);
        }
    }
    branches
}

impl Sequencer {
    pub fn set_variable(&mut self, name: &str, value: bool) -> OperationResult {
        set_ci(&mut self.conditions.variables, name.into(), value);
        Ok(TurnResult::default())
    }

    pub fn get_pending_evaluations(&self) -> &[EvaluationRequest] {
        self.pending_evaluation
            .as_ref()
            .map_or(&[], |pending| pending.requests.as_slice())
    }

    /// Answers every request at the suspended decision for this session.
    pub fn provide_evaluations(
        &mut self,
        expected_session_id: &str,
        answers: Option<&[(i64, bool)]>,
    ) -> OperationResult {
        self.collect_turn(|session, turn| {
            let values = session
                .pending_evaluation
                .as_ref()
                .filter(|_| session.session_id == expected_session_id)
                .and_then(|pending| pending.answers(answers?));
            let Some(values) = values else {
                let expected = PresentationToken {
                    session_id: Some(expected_session_id.into()),
                    presentation_id: 0,
                };
                session.ignore_input(turn, "ProvideEvaluations", &expected);
                return Ok(());
            };
            let pending = session
                .pending_evaluation
                .take()
                .expect("validated pending evaluation");
            session.bump_pending_evaluations();
            session.bump_root_presentation();
            session[pending.lane].status = pending.previous_status;
            session.run_lane_operation(
                pending.lane,
                turn,
                pending.batch_instructions,
                pending.starting_session,
                |session, lane, turn| {
                    session.resume_evaluation(lane, pending.continuation, &values, turn)
                },
            )
        })
    }

    pub(super) fn resolve_condition(&self, step: StepId, index: usize) -> Option<bool> {
        let branch = &self.script[step].conditional_branches()[index];
        let Some(expression) = branch.expression.as_deref() else {
            return Some(true);
        };
        if let Some(value) = self.conditions.evaluate_known(expression) {
            return Some(value);
        }
        (self.condition_mode == UnknownConditionMode::TreatUnknownAsTrue).then_some(true)
    }

    pub(super) fn warn_unknown_condition(
        &mut self,
        lane: LaneId,
        group: StepId,
        index: usize,
        turn: &mut TurnResult,
    ) {
        let branch = &self.script[group].conditional_branches()[index];
        let expression = branch.expression.as_deref().expect("unknown condition");
        self.warn_fallback_once(
            lane,
            turn,
            format!("Unknown condition '{expression}' is treated as false. Define the condition or use host evaluation."),
            branch.line_number,
        );
    }

    pub(super) fn suspend_evaluation(
        &mut self,
        lane: LaneId,
        expressions: Vec<ConditionExpression>,
        continuation: AdvanceContinuation,
        turn: &mut TurnResult,
    ) {
        let requests: Vec<_> = expressions
            .into_iter()
            .map(|condition| {
                self.conditions.evaluation_counter += 1;
                EvaluationRequest {
                    request_id: self.conditions.evaluation_counter,
                    session_id: self.session_id.clone(),
                    expression: condition.expression,
                    line_number: condition.line_number,
                    column_number: condition.column_number,
                }
            })
            .collect();
        turn.evaluation_requests.clone_from(&requests);
        self.pending_evaluation = Some(PendingEvaluation {
            lane,
            requests,
            continuation,
            batch_instructions: self.batch_instructions,
            starting_session: self.starting_session,
            previous_status: self[lane].status,
        });
        self.bump_pending_evaluations();
        self.bump_root_presentation();
        self[lane].status = ExecutionStatus::WaitingForEvaluation;
    }

    pub(super) fn warn_fallback_once(
        &mut self,
        lane: LaneId,
        turn: &mut TurnResult,
        message: impl Into<String>,
        line: u32,
    ) {
        let message = message.into();
        if self[lane]
            .fallback_warnings
            .insert(format!("{line}:{message}"))
        {
            self.trace(lane, turn, TraceKind::Warning, message, Some(line));
        }
    }
}
