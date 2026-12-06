//! Turn deliveries, diagnostics, and retained statement outputs.

use super::{
    AutoPolicyData, ChoicePayload, EvaluationRequest, ExecutionStatus, LaneId,
    LanguageRefreshChange, OperationResult, PresentationToken, RuntimeError, Sequencer, StepType,
    TextPayload, ROOT,
};
use crate::ast::{StepId, StepKind, TagId, TagValue};
use crate::dotnet::{eq_ci, format_f64};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoryOutputKind {
    Content,
    LanguageRefresh,
    TrackEnded,
    SessionEnded,
    SnapshotRestored,
}

#[derive(Debug, Clone)]
pub struct StoryOutput {
    pub kind: StoryOutputKind,
    pub sequence: i64,
    pub session_id: String,
    pub track_id: String,
    pub track_name: Option<String>,
    pub is_main: bool,
    pub token: PresentationToken,
    pub payload: Option<TextPayload>,
    pub choice: Option<ChoicePayload>,
    pub language_change: LanguageRefreshChange,
}

#[derive(Debug, Clone)]
pub struct LanePresentation {
    pub lane_id: String,
    pub lane_name: String,
    pub is_main: bool,
    pub token: PresentationToken,
    pub status: ExecutionStatus,
    pub payload: Option<TextPayload>,
    pub choice: Option<ChoicePayload>,
    pub auto_policy: Option<AutoPolicyData>,
    pub requires_input: bool,
}

#[derive(Debug, Clone)]
pub struct LaneTagDispatch {
    pub session_id: String,
    pub lane_id: String,
    pub lane_name: String,
    pub is_main: bool,
    pub line_number: u32,
    pub tags: Vec<TagId>,
    pub current_payload: Option<TextPayload>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceKind {
    Node,
    Tag,
    Choice,
    Call,
    Return,
    Jump,
    End,
    Error,
    Warning,
    InputIgnored,
}

#[derive(Debug, Clone)]
pub struct ExecutionTrace {
    pub kind: TraceKind,
    pub block: String,
    pub line_number: u32,
    pub message: String,
    pub lane_id: String,
    pub lane_name: String,
}

#[derive(Debug, Clone)]
pub struct ClockResetRequest {
    pub session_id: String,
    pub source_name: String,
    pub clock_id: i64,
    pub line_number: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnDeliveryKind {
    Output,
    LaneTags,
    Diagnostic,
    ClockReset,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TurnDelivery {
    pub kind: TurnDeliveryKind,
    pub index: usize,
}

/// The outputs and dispatch attempts produced by one synchronous operation.
#[derive(Debug, Clone, Default)]
pub struct TurnResult {
    pub outputs: Vec<StoryOutput>,
    pub tag_dispatches: Vec<Vec<TagId>>,
    pub lane_tag_dispatches: Vec<LaneTagDispatch>,
    pub diagnostics: Vec<ExecutionTrace>,
    pub clock_reset_requests: Vec<ClockResetRequest>,
    pub deliveries: Vec<TurnDelivery>,
    pub evaluation_requests: Vec<EvaluationRequest>,
}

pub(super) struct RetainedOutput {
    pub(super) lane: LaneId,
    pub(super) step: StepId,
    pub(super) payload: TextPayload,
}

fn argument_text(value: &TagValue) -> String {
    match value {
        TagValue::String(value) => format!("\"{value}\""),
        TagValue::Bool(value) => if *value { "True" } else { "False" }.into(),
        TagValue::Integer(value) => value.to_string(),
        TagValue::Number(value) => format_f64(*value),
    }
}

impl Sequencer {
    pub(super) fn collect_turn(
        &mut self,
        execute: impl FnOnce(&mut Self, &mut TurnResult) -> Result<(), RuntimeError>,
    ) -> OperationResult {
        let mut turn = TurnResult::default();
        match execute(self, &mut turn) {
            Ok(()) => Ok(turn),
            Err(error) => {
                // The scheduler already traced lane failures before settling or resetting the state.
                if turn
                    .diagnostics
                    .last()
                    .is_none_or(|trace| trace.kind != TraceKind::Error)
                {
                    self.trace_error(ROOT, &mut turn, &error);
                }
                Err(Box::new(super::OperationError { error, turn }))
            }
        }
    }

    pub(super) fn trace(
        &self,
        lane: LaneId,
        turn: &mut TurnResult,
        kind: TraceKind,
        message: impl Into<String>,
        line: Option<u32>,
    ) {
        turn.deliveries.push(TurnDelivery {
            kind: TurnDeliveryKind::Diagnostic,
            index: turn.diagnostics.len(),
        });
        turn.diagnostics.push(ExecutionTrace {
            kind,
            block: self.script[self[lane].flow.block].label.clone(),
            line_number: line.unwrap_or_else(|| self.lane_line(lane)),
            message: message.into(),
            lane_id: self[lane].id.clone(),
            lane_name: self[lane].name.as_str().to_owned(),
        });
    }

    pub(super) fn trace_error(&self, lane: LaneId, turn: &mut TurnResult, error: &RuntimeError) {
        self.trace(
            lane,
            turn,
            TraceKind::Error,
            &error.message,
            error.line.filter(|&line| line > 0),
        );
    }

    pub(super) fn trace_tag(&self, lane: LaneId, turn: &mut TurnResult, id: TagId, line: u32) {
        let tag = &self.script[id];
        let parts: Vec<_> = tag
            .positional_args
            .iter()
            .map(argument_text)
            .chain(
                tag.named_args
                    .iter()
                    .map(|(key, value)| format!("{key}={}", argument_text(value))),
            )
            .collect();
        let message = if parts.is_empty() {
            format!(".{}", tag.name)
        } else {
            format!(".{}({})", tag.name, parts.join(", "))
        };
        self.trace(lane, turn, TraceKind::Tag, message, Some(line));
    }

    pub(super) fn dispatch_tags(
        &self,
        lane: LaneId,
        turn: &mut TurnResult,
        tags: &[TagId],
        line: u32,
    ) {
        for &tag in tags {
            self.trace_tag(lane, turn, tag, line);
        }
        turn.deliveries.push(TurnDelivery {
            kind: TurnDeliveryKind::LaneTags,
            index: turn.lane_tag_dispatches.len(),
        });
        turn.tag_dispatches.push(tags.to_vec());
        turn.lane_tag_dispatches.push(LaneTagDispatch {
            session_id: self.session_id.clone(),
            lane_id: self[lane].id.clone(),
            lane_name: self[lane].name.as_str().to_owned(),
            is_main: lane == ROOT,
            line_number: line,
            tags: tags.to_vec(),
            current_payload: self[lane].payload.clone(),
        });
    }

    pub(super) fn publish_content(&mut self, lane: LaneId, turn: &mut TurnResult) {
        if let Some(slot) = self
            .retained
            .iter()
            .position(|entry| entry.as_ref().is_some_and(|entry| entry.lane == lane))
        {
            self.remove_retained(slot);
        }
        let payload = self[lane].payload.clone();
        if let (Some(step), Some(payload)) = (self[lane].flow.step, &payload) {
            if matches!(self.script[step].kind, StepKind::Text { .. })
                && !payload.content().is_empty()
            {
                let output = Some(RetainedOutput {
                    lane,
                    step,
                    payload: payload.clone(),
                });
                // Preserve retained ordering on replacement and reuse released slots in LIFO order.
                if let Some(slot) = self.free_retained.pop() {
                    self.retained[slot] = output;
                } else {
                    self.retained.push(output);
                }
            }
        }
        self.publish_output(
            StoryOutputKind::Content,
            lane,
            payload,
            self[lane].choice.clone(),
            LanguageRefreshChange::Unchanged,
            turn,
        );
    }

    pub(super) fn publish_end(
        &mut self,
        lane: LaneId,
        kind: StoryOutputKind,
        turn: &mut TurnResult,
    ) {
        self.publish_output(
            kind,
            lane,
            None,
            None,
            LanguageRefreshChange::Unchanged,
            turn,
        );
    }

    pub(super) fn publish_output(
        &mut self,
        kind: StoryOutputKind,
        lane: LaneId,
        payload: Option<TextPayload>,
        choice: Option<ChoicePayload>,
        language_change: LanguageRefreshChange,
        turn: &mut TurnResult,
    ) {
        self.output_sequence = self.output_sequence.wrapping_add(1);
        let presentation_id = payload
            .as_ref()
            .map(|p| p.presentation_id)
            .or_else(|| choice.as_ref().map(|c| c.presentation_id))
            .unwrap_or_default();
        turn.deliveries.push(TurnDelivery {
            kind: TurnDeliveryKind::Output,
            index: turn.outputs.len(),
        });
        turn.outputs.push(StoryOutput {
            kind,
            sequence: self.output_sequence,
            session_id: self.session_id.clone(),
            track_id: self[lane].id.clone(),
            track_name: (!self[lane].name.is_empty()).then(|| self[lane].name.as_str().to_owned()),
            is_main: lane == ROOT,
            token: self.token_for(presentation_id),
            payload,
            choice,
            language_change,
        });
    }

    pub(super) fn is_active_presentation(&self) -> bool {
        self[ROOT].presentation_id > 0
            && matches!(
                self[ROOT].status,
                ExecutionStatus::SuspendedAtBeat | ExecutionStatus::AwaitingChoice
            )
    }

    pub(super) fn matches_current_presentation(&self, token: &PresentationToken) -> bool {
        !self.session_id.is_empty()
            && token.session_id() == self.session_id
            && token.presentation_id == self[ROOT].presentation_id
            && self.is_active_presentation()
    }

    fn lane_presentation(&self, lane: LaneId, retained: Option<&TextPayload>) -> LanePresentation {
        let state = &self[lane];
        let id = retained.map_or(state.presentation_id, |payload| payload.presentation_id);
        let requires_input = lane == ROOT
            && id == state.presentation_id
            && (state.status == ExecutionStatus::AwaitingChoice
                || (state.status == ExecutionStatus::SuspendedAtBeat
                    && !state.auto_policy.is_some_and(|policy| policy.data.enabled)
                    && state.payload.as_ref().is_some_and(|payload| {
                        payload.step_type == StepType::Text
                            && !payload
                                .tags
                                .iter()
                                .any(|&tag| eq_ci(&self.script[tag].name, "next"))
                    })));
        LanePresentation {
            lane_id: state.id.clone(),
            lane_name: state.name.as_str().to_owned(),
            is_main: lane == ROOT,
            token: self.token_for(id),
            status: state.status,
            payload: retained.or(state.payload.as_ref()).cloned(),
            choice: if retained.is_some() {
                None
            } else {
                state.choice.clone()
            },
            auto_policy: state.auto_policy.map(|policy| policy.data),
            requires_input,
        }
    }

    pub fn get_active_presentations(&self) -> Vec<LanePresentation> {
        self.get_lane_presentation(&self[ROOT].id)
            .into_iter()
            .collect()
    }

    pub fn get_lane_presentation(&self, lane_id: &str) -> Option<LanePresentation> {
        (self[ROOT].id == lane_id && self.is_active_presentation())
            .then(|| self.lane_presentation(ROOT, None))
    }

    pub fn get_presentation(&self, token: &PresentationToken) -> Option<LanePresentation> {
        self.matches_current_presentation(token)
            .then(|| self.lane_presentation(ROOT, None))
    }

    pub fn get_retained_presentations(&self) -> Vec<LanePresentation> {
        let mut presentations: Vec<_> = self
            .retained
            .iter()
            .flatten()
            .map(|entry| self.lane_presentation(entry.lane, Some(&entry.payload)))
            .collect();
        if self[ROOT].status == ExecutionStatus::AwaitingChoice {
            presentations.push(self.lane_presentation(ROOT, None));
        }
        presentations
    }

    fn remove_retained(&mut self, slot: usize) {
        let entry = self.retained[slot]
            .take()
            .expect("occupied retained output slot");
        self.free_retained.push(slot);
        self.recycle_ended_lane(entry.lane);
    }

    pub fn release_output(&mut self, token: &PresentationToken) -> OperationResult {
        if token.session_id.as_deref() == Some(&self.session_id) {
            if self[ROOT]
                .payload
                .as_ref()
                .is_some_and(|payload| payload.presentation_id == token.presentation_id)
            {
                self.released_main_output = Some(token.clone());
            }
            if let Some(slot) = self.retained.iter().position(|entry| {
                entry
                    .as_ref()
                    .is_some_and(|entry| entry.payload.presentation_id == token.presentation_id)
            }) {
                self.remove_retained(slot);
            }
        }
        Ok(TurnResult::default())
    }
}
