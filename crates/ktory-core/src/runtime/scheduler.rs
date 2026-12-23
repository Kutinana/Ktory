//! The Main and auxiliary lanes share one instruction pipeline and batch budget.

use super::{
    ExecutionStatus, Lane, LaneId, RuntimeError, Sequencer, StoryOutputKind, TraceKind, TurnResult,
    ROOT,
};
use crate::ast::{get_ci, BlockId, Script, StepId, StepKind, TagId, TagValue};
use crate::dotnet::eq_ci;
use crate::validator::{ClockKind, TrackKind};
use std::collections::HashMap;

#[derive(Clone, Copy)]
enum BeatTag {
    Host,
    Clock(ClockKind),
    Track(TrackKind),
    Anchor,
    Loop,
}

impl BeatTag {
    fn new(name: &str) -> Self {
        if let Some(kind) = ClockKind::from_name(name) {
            Self::Clock(kind)
        } else if let Some(kind) = TrackKind::from_name(name) {
            Self::Track(kind)
        } else if eq_ci(name, "at") {
            Self::Anchor
        } else if eq_ci(name, "loop") {
            Self::Loop
        } else {
            Self::Host
        }
    }
}

/// Cache immutable control metadata after taking ownership of the public script.
pub(super) struct BeatControls {
    tags: Vec<BeatTag>,
    anchors: HashMap<StepId, TagId>,
    loops: HashMap<StepId, i32>,
    has_controls: bool,
}

impl BeatControls {
    pub(super) fn new(script: &Script) -> Self {
        let tags: Vec<_> = script
            .tags
            .iter()
            .map(|tag| BeatTag::new(&tag.name))
            .collect();
        let has_controls = tags
            .iter()
            .any(|kind| matches!(kind, BeatTag::Clock(_) | BeatTag::Track(_)));
        let mut anchors = HashMap::new();
        let mut loops = HashMap::new();
        if tags
            .iter()
            .any(|kind| matches!(kind, BeatTag::Anchor | BeatTag::Loop))
        {
            for (index, step) in script.steps.iter().enumerate() {
                let step_id = StepId(index as u32);
                for &tag in &step.tags {
                    match tags[tag.0 as usize] {
                        BeatTag::Anchor => {
                            anchors.entry(step_id).or_insert(tag);
                        }
                        BeatTag::Loop => {
                            loops.entry(step_id).or_insert_with(|| {
                                get_ci(&script[tag].named_args, "count").map_or(-1, |count| {
                                    (count.number().unwrap_or(1.0) as i32).max(1)
                                })
                            });
                        }
                        _ => {}
                    }
                }
            }
        }
        Self {
            tags,
            anchors,
            loops,
            has_controls,
        }
    }

    pub(super) fn anchor(&self, step: StepId) -> Option<TagId> {
        self.anchors.get(&step).copied()
    }

    pub(super) fn loop_limit(&self, step: StepId) -> Option<i32> {
        self.loops.get(&step).copied()
    }
}

impl Sequencer {
    pub(super) fn run_lane_operation(
        &mut self,
        lane: LaneId,
        turn: &mut TurnResult,
        batch_instructions: i64,
        starting_session: bool,
        action: impl FnOnce(&mut Self, LaneId, &mut TurnResult) -> Result<(), RuntimeError>,
    ) -> Result<(), RuntimeError> {
        self.operation_lane = lane;
        self.batch_instructions = batch_instructions;
        self.starting_session = starting_session;
        let result = action(self, lane, turn).and_then(|()| {
            self.settle_completed_lane(lane, turn);
            self.drain_lanes(turn)
        });
        if let Err(error) = &result {
            self.trace_error(self.operation_lane, turn, error);
            if starting_session {
                self.invalidate_session_core();
                self[ROOT].status = ExecutionStatus::Error;
            } else if self.active_lanes.len() > 1 {
                for lane in self.active_lanes.clone() {
                    self[lane].status = ExecutionStatus::Error;
                    self[lane].presentation_id = 0;
                    self.clear_lane_payload(lane);
                    self.clear_lane_choice(lane);
                }
                self.ready_lanes.clear();
            }
        }
        self.operation_lane = ROOT;
        self.starting_session = false;
        result
    }

    fn drain_lanes(&mut self, turn: &mut TurnResult) -> Result<(), RuntimeError> {
        loop {
            self.drain_ready_lanes(turn)?;
            if self.session_ended
                || self.pending_evaluation.is_some()
                || !self.release_clock_gates(turn)?
            {
                return Ok(());
            }
            for lane in self.active_lanes.clone() {
                // Settling Main can retire the remaining lanes in the sweep.
                if self.session_ended {
                    break;
                }
                self.settle_completed_lane(lane, turn);
            }
        }
    }

    fn drain_ready_lanes(&mut self, turn: &mut TurnResult) -> Result<(), RuntimeError> {
        while !self.session_ended && self.pending_evaluation.is_none() {
            let Some(lane) = self.ready_lanes.pop_front() else {
                break;
            };
            self.operation_lane = lane;
            if self[lane].status != ExecutionStatus::Ready {
                continue;
            }
            let resumed_beat = match self[lane].pending_track_step {
                Some(step) => self.process_beat_step(lane, step, true, turn)?,
                None => false,
            };
            if !resumed_beat {
                self.advance(lane, turn)?;
            }
            self.settle_completed_lane(lane, turn);
        }
        Ok(())
    }

    pub(super) fn reset_execution_lanes(&mut self) {
        self.lanes.clear();
        self.lanes.push(Some(Lane::root()));
        self.free_lanes.clear();
        self.active_lanes.clear();
        self.active_lanes.push(ROOT);
        self.ready_lanes.clear();
        self.named_tracks.clear();
        self.clocks = Default::default();
        self.lane_counter = 0;
        self.session_ended = false;
        self.operation_lane = ROOT;
        self.retained.clear();
        self.auxiliary_retained_slots.clear();
        self.clear_visited_items();
        #[cfg(feature = "snapshots")]
        self.unpaired_step_ids.clear();
        self.free_retained.clear();
        self.released_main_output = None;
        self.output_sequence = 0;
        self.pending_evaluation = None;
        self.conditions.reset_evaluation_counter();
        self.revisions.bump_all();
    }

    fn create_lane(&mut self, block: BlockId, name: String) -> LaneId {
        self.lane_counter = self.lane_counter.wrapping_add(1);
        let lane = Lane::new(block, format!("track-{}", self.lane_counter), name.into());
        let id = if let Some(slot) = self.free_lanes.pop() {
            self.lanes[slot.0] = Some(lane);
            slot
        } else {
            let id = LaneId(self.lanes.len());
            self.lanes.push(Some(lane));
            id
        };
        self.active_lanes.push(id);
        self.ready_lanes.push_back(id);
        id
    }

    pub(super) fn recycle_ended_lane(&mut self, lane: LaneId) {
        if lane != ROOT && !self.active_lanes.contains(&lane) && self[lane].retained_slot.is_none()
        {
            self.lanes[lane.0] = None;
            self.free_lanes.push(lane);
        }
    }

    fn settle_completed_lane(&mut self, lane: LaneId, turn: &mut TurnResult) {
        if self[lane].status != ExecutionStatus::Completed {
            return;
        }
        if lane == ROOT {
            if self.session_ended {
                return;
            }
            self.session_ended = true;
            while let Some(&auxiliary) = self.active_lanes.get(1) {
                self[auxiliary].status = ExecutionStatus::Completed;
                self.settle_completed_lane(auxiliary, turn);
            }
            self.ready_lanes.clear();
            self.release_lane_clocks(lane);
            if !self.clocks.active.is_empty() {
                self.clocks.clear_active();
                self.bump_clocks();
            }
            self.publish_end(lane, StoryOutputKind::SessionEnded, turn);
            return;
        }
        let Some(index) = self.active_lanes.iter().position(|&id| id == lane) else {
            return;
        };
        self.active_lanes.remove(index);
        self.ready_lanes.retain(|&id| id != lane);
        if let Some((_, entry)) = self
            .named_tracks
            .iter_mut()
            .find(|(_, id)| *id == Some(lane))
        {
            *entry = None;
        }
        self.release_lane_clocks(lane);
        self[lane].flow.clear_stacks();
        self.publish_end(lane, StoryOutputKind::TrackEnded, turn);
        if !self.session_ended
            && self[ROOT].status == ExecutionStatus::WaitingForTrack
            && self[ROOT].pending_track == Some(lane)
        {
            self[ROOT].pending_track = None;
            self[ROOT].status = ExecutionStatus::Ready;
            self.ready_lanes.push_back(ROOT);
        }
        self.recycle_ended_lane(lane);
    }

    fn apply_track_operation(
        &mut self,
        lane: LaneId,
        tag: TagId,
        kind: TrackKind,
        line: u32,
        created: Option<LaneId>,
        turn: &mut TurnResult,
    ) -> Result<Option<LaneId>, RuntimeError> {
        if lane != ROOT {
            return Ok(None);
        }
        if kind == TrackKind::AwaitCreated {
            self.wait_for_track(created);
            return Ok(None);
        }
        let name = match get_ci(&self.script[tag].named_args, "name") {
            Some(TagValue::String(name)) => Some(name.as_str()),
            _ => None,
        };
        let named =
            name.and_then(|name| self.named_tracks.iter().find(|(key, _)| key.matches(name)));
        if kind == TrackKind::Create {
            if let Some((_, existing)) = named {
                return Ok(*existing);
            }
            let Some(TagValue::String(source)) = get_ci(&self.script[tag].named_args, "source")
            else {
                return Err(RuntimeError::execution("Track declaration has no source.")
                    .with_location(line, 1));
            };
            let Some(block) = self.flow_targets.track_source(tag) else {
                self.trace(
                    lane,
                    turn,
                    TraceKind::Warning,
                    format!("Track source '{source}' is unavailable."),
                    Some(line),
                );
                return Ok(None);
            };
            if self.active_lanes.len() as i64 >= i64::from(self.max_active_lanes) {
                return Err(RuntimeError::execution(format!(
                    "Active playhead budget of {} exceeded.",
                    self.max_active_lanes,
                ))
                .with_location(line, 1));
            }
            let name = name.map(str::to_owned);
            let auxiliary = self.create_lane(block, name.clone().unwrap_or_default());
            if let Some(name) = name {
                self.named_tracks.push((name.into(), Some(auxiliary)));
            }
            return Ok(Some(auxiliary));
        }
        let Some((_, target)) = named else {
            if kind == TrackKind::Await {
                let name = name.unwrap_or_default();
                self.trace(lane, turn, TraceKind::Warning, format!(
                    "Track '{name}' has not been started; awaitTrack does not wait for future creation."
                ), Some(line));
            }
            return Ok(None);
        };
        if kind == TrackKind::Stop {
            if let Some(target) = *target {
                self[target].status = ExecutionStatus::Completed;
                self.settle_completed_lane(target, turn);
            }
        } else {
            self.wait_for_track(*target);
        }
        Ok(None)
    }

    fn wait_for_track(&mut self, target: Option<LaneId>) {
        if let Some(target) = target {
            self[ROOT].pending_track = Some(target);
            self[ROOT].status = ExecutionStatus::WaitingForTrack;
            self[ROOT].presentation_id = 0;
        }
    }

    fn dispatch_beat_tags(
        &mut self,
        lane: LaneId,
        step: StepId,
        start: usize,
        turn: &mut TurnResult,
    ) -> Result<usize, RuntimeError> {
        let tag_count = self.script[step].tags.len();
        let line = self.script[step].line_number;
        if !self.beat_controls.has_controls {
            if start < tag_count {
                self.dispatch_tags(lane, turn, &self.script[step].tags[start..], line);
            }
            return Ok(tag_count);
        }
        let mut host_start = start;
        let mut created = None;
        for index in start..tag_count {
            let tag = self.script[step].tags[index];
            let kind = self.beat_controls.tags[tag.0 as usize];
            if !matches!(kind, BeatTag::Clock(_) | BeatTag::Track(_)) {
                continue;
            }
            if host_start < index {
                self.dispatch_tags(lane, turn, &self.script[step].tags[host_start..index], line);
            }
            self.trace_tag(lane, turn, tag, line);
            match kind {
                BeatTag::Clock(kind) => {
                    self.apply_clock_operation(lane, step, index, kind, turn)?
                }
                BeatTag::Track(kind) => {
                    created = self.apply_track_operation(lane, tag, kind, line, created, turn)?;
                }
                _ => unreachable!("host tags have already been skipped"),
            }
            if self[lane].status == ExecutionStatus::WaitingForTrack {
                return Ok(index + 1);
            }
            host_start = index + 1;
        }
        if host_start < tag_count {
            self.dispatch_tags(lane, turn, &self.script[step].tags[host_start..], line);
        }
        Ok(tag_count)
    }

    pub(super) fn immediate_control_directive(&self, step: StepId) -> bool {
        if !matches!(&self.script[step].kind, StepKind::Directive { name } if name.is_empty()) {
            return false;
        }
        let mut control = false;
        for &tag in &self.script[step].tags {
            match self.beat_controls.tags[tag.0 as usize] {
                BeatTag::Clock(_) | BeatTag::Track(_) => control = true,
                BeatTag::Host => return false,
                BeatTag::Anchor | BeatTag::Loop => {}
            }
        }
        control
    }

    pub(super) fn process_beat_step(
        &mut self,
        lane: LaneId,
        step: StepId,
        resume_track_wait: bool,
        turn: &mut TurnResult,
    ) -> Result<bool, RuntimeError> {
        if !resume_track_wait {
            if self.try_wait_for_clock(lane, step)? {
                return Ok(true);
            }
            let name = match &self.script[step].kind {
                StepKind::Text { .. } => "text",
                _ => "directive",
            };
            self.trace(
                lane,
                turn,
                TraceKind::Node,
                name,
                Some(self.script[step].line_number),
            );
        }
        let start = if resume_track_wait {
            self[lane].pending_tag_index
        } else {
            0
        };
        let next_tag = self.dispatch_beat_tags(lane, step, start, turn)?;
        if self[lane].status == ExecutionStatus::WaitingForTrack {
            self[lane].pending_track_step = Some(step);
            self[lane].pending_tag_index = next_tag;
            return Ok(true);
        }
        self[lane].pending_track_step = None;
        self[lane].pending_tag_index = 0;
        if self.immediate_control_directive(step) {
            self[lane].status = ExecutionStatus::Ready;
            self[lane].presentation_id = 0;
            return Ok(false);
        }
        let id = self.next_presentation_id();
        let payload = self.create_beat_payload(lane, step, id, self[lane].auto_policy, turn);
        self[lane].presentation_id = id;
        self[lane].payload = Some(payload);
        if lane == ROOT {
            self.bump_payload();
        }
        self[lane].status = ExecutionStatus::SuspendedAtBeat;
        self.publish_content(lane, turn);
        if lane != ROOT {
            self[lane].status = ExecutionStatus::Ready;
            self[lane].presentation_id = 0;
            self.clear_lane_payload(lane);
            self.ready_lanes.push_back(lane);
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stopping_a_queued_track_retires_it_before_reusing_its_slot() {
        let script = crate::parse(
            "#.track(source=Stopped, name=stopMe).stopTrack(stopMe).awaitTrack(stopMe)\n\
             #.track(source=Live).await\n\
             : main\n\
             === Stopped ===\n  : never\n\
             === Live ===\n  : auxiliary",
        )
        .unwrap();
        let mut session = Sequencer::new(script);
        let turn = session.start(None, None, None).unwrap();
        let outputs: Vec<_> = turn
            .outputs
            .iter()
            .map(|output| {
                (
                    output.kind,
                    output.track_id.as_str(),
                    output.payload.as_ref().map(|payload| payload.content()),
                )
            })
            .collect();
        assert_eq!(
            outputs,
            [
                (StoryOutputKind::TrackEnded, "track-1", None),
                (StoryOutputKind::Content, "track-2", Some("auxiliary")),
                (StoryOutputKind::TrackEnded, "track-2", None),
                (StoryOutputKind::Content, "root", Some("main")),
            ]
        );
    }
}
