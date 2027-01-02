//! Turn deliveries, diagnostics, and retained statement outputs.

use super::{
    AutoPolicyData, ChoicePayload, EvaluationRequest, ExecutionStatus, LaneId,
    LanguageRefreshChange, OperationResult, PresentationToken, RuntimeError, Sequencer, StepType,
    TextPayload, ROOT,
};
use crate::ast::{StepId, StepKind, TagId, TagValue};
use crate::dotnet::{eq_ci, format_f64};
use std::fmt::Write;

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

#[derive(Debug, Clone, PartialEq)]
pub struct LanePresentationMetadata<'a> {
    pub lane_id: &'a str,
    pub lane_name: &'a str,
    pub is_main: bool,
    pub session_id: &'a str,
    pub presentation_id: i64,
    pub status: ExecutionStatus,
    pub auto_policy: Option<AutoPolicyData>,
    pub requires_input: bool,
}

impl LanePresentation {
    pub fn metadata(&self) -> LanePresentationMetadata<'_> {
        LanePresentationMetadata {
            lane_id: &self.lane_id,
            lane_name: &self.lane_name,
            is_main: self.is_main,
            session_id: self.token.session_id(),
            presentation_id: self.token.presentation_id,
            status: self.status,
            auto_policy: self.auto_policy,
            requires_input: self.requires_input,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LaneTagDispatch {
    #[cfg(feature = "multi-file-projects")]
    pub file_path: Option<String>,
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
    #[cfg(feature = "multi-file-projects")]
    pub file_path: Option<String>,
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
    pub(super) presentation_id: i64,
    // An active presentation is stored on the lane. When the lane advances
    // without replacing it, the retained output takes ownership until release.
    pub(super) payload: Option<TextPayload>,
}

fn write_arguments(
    message: &mut String,
    positional: &[TagValue],
    named: &[(String, TagValue)],
) -> std::fmt::Result {
    message.push('(');
    let mut separator = "";
    for (name, value) in positional
        .iter()
        .map(|value| (None, value))
        .chain(named.iter().map(|(name, value)| (Some(name), value)))
    {
        message.push_str(separator);
        separator = ", ";
        if let Some(name) = name {
            message.push_str(name);
            message.push('=');
        }
        write_argument_text(message, value)?;
    }
    message.push(')');
    Ok(())
}

fn write_argument_text(message: &mut String, value: &TagValue) -> std::fmt::Result {
    match value {
        TagValue::String(value) => write!(message, "\"{value}\""),
        TagValue::Bool(value) => message.write_str(if *value { "True" } else { "False" }),
        TagValue::Integer(value) => write!(message, "{value}"),
        TagValue::Number(value) => message.write_str(&format_f64(*value)),
        TagValue::Parameterized(value) => {
            message.push_str(&value.name);
            write_arguments(message, &value.positional_args, &value.named_args)
        }
    }
}

impl Sequencer {
    /// Turns the execution trace on or off. It is on by default. Warnings,
    /// errors, ignored-input diagnostics, and all story deliveries stay active.
    pub fn set_trace_enabled(&mut self, enabled: bool) {
        self.trace_enabled = enabled;
    }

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
        if !self.trace_enabled
            && !matches!(
                kind,
                TraceKind::Error | TraceKind::Warning | TraceKind::InputIgnored
            )
        {
            return;
        }
        turn.deliveries.push(TurnDelivery {
            kind: TurnDeliveryKind::Diagnostic,
            index: turn.diagnostics.len(),
        });
        turn.diagnostics.push(ExecutionTrace {
            #[cfg(feature = "multi-file-projects")]
            file_path: self
                .script
                .block_file_path(self[lane].flow.block)
                .map(str::to_owned),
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
        if !self.trace_enabled {
            return;
        }
        let tag = &self.script[id];
        let mut message = String::with_capacity(tag.name.len() + 1);
        message.push('.');
        message.push_str(&tag.name);
        if !tag.positional_args.is_empty() || !tag.named_args.is_empty() {
            write_arguments(&mut message, &tag.positional_args, &tag.named_args)
                .expect("writing to a String cannot fail");
        }
        self.trace(lane, turn, TraceKind::Tag, message, Some(line));
    }

    pub(super) fn dispatch_tags(
        &self,
        lane: LaneId,
        turn: &mut TurnResult,
        tags: &[TagId],
        line: u32,
    ) {
        if self.trace_enabled {
            for &tag in tags {
                self.trace_tag(lane, turn, tag, line);
            }
        }
        turn.deliveries.push(TurnDelivery {
            kind: TurnDeliveryKind::LaneTags,
            index: turn.lane_tag_dispatches.len(),
        });
        turn.tag_dispatches.push(tags.to_vec());
        turn.lane_tag_dispatches.push(LaneTagDispatch {
            #[cfg(feature = "multi-file-projects")]
            file_path: self
                .script
                .block_file_path(self[lane].flow.block)
                .map(str::to_owned),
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
        if let Some(slot) = self[lane].retained_slot {
            self.remove_retained(slot);
        }
        if let (Some(step), Some(payload)) = (self[lane].flow.step, &self[lane].payload) {
            if matches!(self.script[step].kind, StepKind::Text { .. })
                && !payload.content().is_empty()
            {
                let presentation_id = payload.presentation_id;
                let output = Some(RetainedOutput {
                    lane,
                    step,
                    presentation_id,
                    payload: None,
                });
                // Preserve retained ordering on replacement and reuse released slots in LIFO order.
                let slot = if let Some(slot) = self.free_retained.pop() {
                    self.retained[slot] = output;
                    slot
                } else {
                    let slot = self.retained.len();
                    self.retained.push(output);
                    slot
                };
                self[lane].retained_slot = Some(slot);
                if lane != ROOT {
                    self.auxiliary_retained_slots.insert(presentation_id, slot);
                }
                self.mark_retained_slot(slot);
            }
        }
        self.publish_output(
            StoryOutputKind::Content,
            lane,
            self[lane].payload.clone(),
            self[lane].choice.clone(),
            LanguageRefreshChange::Unchanged,
            turn,
        );
    }

    pub(super) fn clear_lane_payload(&mut self, lane: LaneId) {
        let payload = self[lane].payload.take();
        if lane == ROOT && payload.is_some() {
            self.bump_payload();
        }
        if let Some(slot) = self[lane].retained_slot {
            let entry = self.retained[slot].as_mut().expect("retained lane slot");
            if entry.payload.is_none() {
                debug_assert!(payload
                    .as_ref()
                    .is_some_and(|text| text.presentation_id == entry.presentation_id));
                entry.payload = payload;
            }
        }
    }

    pub(super) fn retained_payload<'a>(&'a self, entry: &'a RetainedOutput) -> &'a TextPayload {
        entry.payload.as_ref().unwrap_or_else(|| {
            self[entry.lane]
                .payload
                .as_ref()
                .expect("retained active payload")
        })
    }

    #[cfg(feature = "snapshots")]
    pub(super) fn rebind_retained_lanes(&mut self) {
        for slot in 0..self.retained.len() {
            let Some(entry) = &self.retained[slot] else {
                continue;
            };
            let (lane, presentation) = (entry.lane, entry.presentation_id);
            if lane != ROOT {
                self.auxiliary_retained_slots.insert(presentation, slot);
            }
            self[lane].retained_slot = Some(slot);
            if self[lane]
                .payload
                .as_ref()
                .is_some_and(|p| p.presentation_id == presentation)
            {
                self.retained[slot].as_mut().unwrap().payload = None;
            }
        }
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

    /// Check the session and active Main beat without materializing a presentation.
    pub fn matches_current_presentation(&self, token: &PresentationToken) -> bool {
        !self.session_id.is_empty()
            && token.session_id() == self.session_id
            && token.presentation_id == self[ROOT].presentation_id
            && self.is_active_presentation()
    }

    fn lane_requires_input(&self, lane: LaneId, id: i64) -> bool {
        let state = &self[lane];
        lane == ROOT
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
                    })))
    }

    fn lane_presentation(&self, lane: LaneId, retained: Option<&TextPayload>) -> LanePresentation {
        let state = &self[lane];
        let id = retained.map_or(state.presentation_id, |payload| payload.presentation_id);
        let requires_input = self.lane_requires_input(lane, id);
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

    /// Returns root lane presentation metadata without cloning payload or choice.
    pub fn get_root_presentation_metadata(&self) -> Option<LanePresentationMetadata<'_>> {
        self.is_active_presentation().then(|| {
            let state = &self[ROOT];
            LanePresentationMetadata {
                lane_id: &state.id,
                lane_name: state.name.as_str(),
                is_main: true,
                session_id: &self.session_id,
                presentation_id: state.presentation_id,
                status: state.status,
                auto_policy: state.auto_policy.map(|policy| policy.data),
                requires_input: self.lane_requires_input(ROOT, state.presentation_id),
            }
        })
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
            .map(|entry| self.lane_presentation(entry.lane, Some(self.retained_payload(entry))))
            .collect();
        if self[ROOT].status == ExecutionStatus::AwaitingChoice {
            presentations.push(self.lane_presentation(ROOT, None));
        }
        presentations
    }

    pub(super) fn mark_retained_slot(&mut self, slot: usize) {
        if let Some(slots) = &mut self.retained_updates {
            if slots.last() != Some(&slot) {
                slots.push(slot);
            }
        }
    }

    /// Observe changed physical slots in the same order as the full retained view.
    /// Start with a reset and reset again when the session identity changes.
    /// An awaiting Main choice follows the text slots in the full view.
    pub fn take_retained_updates(&mut self, reset: bool) -> Vec<(usize, Option<LanePresentation>)> {
        let mut slots = self.retained_updates.take().unwrap_or_default();
        if reset {
            slots.clear();
            slots.extend(0..self.retained.len());
        } else {
            slots.sort_unstable();
            slots.dedup();
        }
        let updates = slots
            .iter()
            .map(|&slot| {
                let value = self
                    .retained
                    .get(slot)
                    .and_then(Option::as_ref)
                    .map(|entry| {
                        self.lane_presentation(entry.lane, Some(self.retained_payload(entry)))
                    });
                (slot, value)
            })
            .collect();
        slots.clear();
        self.retained_updates = Some(slots);
        updates
    }

    fn remove_retained(&mut self, slot: usize) {
        let entry = self.retained[slot]
            .take()
            .expect("occupied retained output slot");
        self[entry.lane].retained_slot = None;
        if entry.lane != ROOT {
            self.auxiliary_retained_slots.remove(&entry.presentation_id);
        }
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
            let slot = self[ROOT]
                .retained_slot
                .filter(|&slot| {
                    self.retained[slot]
                        .as_ref()
                        .is_some_and(|entry| entry.presentation_id == token.presentation_id)
                })
                .or_else(|| {
                    self.auxiliary_retained_slots
                        .get(&token.presentation_id)
                        .copied()
                });
            if let Some(slot) = slot {
                self.remove_retained(slot);
            }
        }
        Ok(TurnResult::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_trace_keeps_host_deliveries_and_ignored_input() {
        let mut session = Sequencer::new(crate::parse(": line .cue(key=\"fanfare\")").unwrap());
        let traced = session.start(None, None, None).unwrap();
        assert!(traced
            .diagnostics
            .iter()
            .any(|event| event.kind == TraceKind::Tag && event.message == ".cue(key=\"fanfare\")"));

        session.set_trace_enabled(false);
        let turn = session.start(None, None, None).unwrap();
        assert!(turn.diagnostics.is_empty());
        assert_eq!(turn.tag_dispatches, traced.tag_dispatches);
        assert_eq!(
            turn.lane_tag_dispatches[0].tags,
            traced.lane_tag_dispatches[0].tags
        );
        assert_eq!(turn.outputs[0].payload.as_ref().unwrap().content(), "line");
        assert_eq!(
            turn.deliveries
                .iter()
                .map(|delivery| delivery.kind)
                .collect::<Vec<_>>(),
            [TurnDeliveryKind::LaneTags, TurnDeliveryKind::Output],
        );
        let ignored = session.step_with_token(&traced.outputs[0].token).unwrap();
        assert_eq!(ignored.diagnostics[0].kind, TraceKind::InputIgnored);
    }

    #[cfg(feature = "snapshots")]
    #[test]
    fn retained_main_payload_survives_a_gate_after_its_input_is_cleared() {
        let source = "#.clock(name=cue)\n: before\n  @fr: avant\n: after .at(1, clock=cue)";
        let mut session = Sequencer::new(crate::parse(source).unwrap());
        let turn = session.start(None, None, None).unwrap();
        let token = &turn.outputs[0].token;
        assert!(session.retained[0].as_ref().unwrap().payload.is_none());

        session.step_with_token(token).unwrap();
        assert_eq!(session.status(), ExecutionStatus::WaitingForClock);
        assert!(session.current_payload().is_none());
        let retained = session.get_retained_presentations();
        assert_eq!(&retained[0].token, token);
        assert_eq!(retained[0].payload.as_ref().unwrap().content(), "before");

        let snapshot = session.export_snapshot().unwrap();
        let mut restored = Sequencer::new(crate::parse(source).unwrap());
        restored.restore_snapshot(&snapshot).unwrap();
        assert_eq!(restored.export_snapshot().unwrap(), snapshot);
        restored.set_language(Some("fr")).unwrap();
        let retained = restored.get_retained_presentations();
        assert_eq!(retained[0].payload.as_ref().unwrap().content(), "avant");
        assert!(restored.current_payload().is_none());
    }
}
