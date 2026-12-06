//! The Main and auxiliary lanes share one instruction pipeline and batch budget.

use super::{
    ExecutionStatus, Lane, LaneId, RuntimeError, RuntimeErrorKind, Sequencer, StoryOutputKind,
    TraceKind, TurnResult, ROOT,
};
use crate::ast::{get_ci, BlockId, StepId, StepKind, TagId, TagValue};
use crate::dotnet::eq_ci;
use crate::validator::TrackKind;

fn is_clock_operation(name: &str) -> bool {
    ["clock", "defaultClock", "resetClock"]
        .iter()
        .any(|candidate| eq_ci(name, candidate))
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
            self.drain_ready_lanes(turn)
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
                    self[lane].payload = None;
                    self[lane].choice = None;
                }
                self.ready_lanes.clear();
            } else if error.kind == RuntimeErrorKind::Unsupported {
                self[ROOT].status = ExecutionStatus::Error;
            }
        }
        self.operation_lane = ROOT;
        self.starting_session = false;
        result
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
        self.lane_counter = 0;
        self.session_ended = false;
        self.operation_lane = ROOT;
        self.retained.clear();
        self.free_retained.clear();
        self.released_main_output = None;
        self.output_sequence = 0;
        self.pending_evaluation = None;
        self.conditions.reset_evaluation_counter();
    }

    fn create_lane(&mut self, block: BlockId, name: String) -> LaneId {
        self.lane_counter += 1;
        let lane = Lane::new(block, format!("track-{}", self.lane_counter), name);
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
        if lane != ROOT
            && !self.active_lanes.contains(&lane)
            && !self
                .retained
                .iter()
                .flatten()
                .any(|output| output.lane == lane)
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
        let named = name.and_then(|name| self.named_tracks.iter().find(|(key, _)| key == name));
        if kind == TrackKind::Create {
            if let Some((_, existing)) = named {
                return Ok(*existing);
            }
            let Some(TagValue::String(source)) = get_ci(&self.script[tag].named_args, "source")
            else {
                return Err(RuntimeError::execution("Track declaration has no source.")
                    .with_location(line, 1));
            };
            let Some(block) = self.script.find_block(source) else {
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
                self.named_tracks.push((name, Some(auxiliary)));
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
        let tags = self.script[step].tags.clone();
        let line = self.script[step].line_number;
        let mut host_start = start;
        let mut created = None;
        for (index, &tag) in tags.iter().enumerate().skip(start) {
            let name = &self.script[tag].name;
            let clock = is_clock_operation(name);
            let track = TrackKind::from_name(name);
            if !clock && track.is_none() {
                continue;
            }
            if host_start < index {
                self.dispatch_tags(lane, turn, &tags[host_start..index], line);
            }
            self.trace_tag(lane, turn, tag, line);
            if clock {
                return Err(RuntimeError::unsupported_clock(
                    &self.script[tag].name,
                    line,
                ));
            }
            if let Some(kind) = track {
                created = self.apply_track_operation(lane, tag, kind, line, created, turn)?;
            }
            if self[lane].status == ExecutionStatus::WaitingForTrack {
                return Ok(index + 1);
            }
            host_start = index + 1;
        }
        if host_start < tags.len() {
            self.dispatch_tags(lane, turn, &tags[host_start..], line);
        }
        Ok(tags.len())
    }

    fn immediate_control_directive(&self, step: StepId) -> bool {
        if !matches!(&self.script[step].kind, StepKind::Directive { name } if name.is_empty()) {
            return false;
        }
        let mut control = false;
        for &tag in &self.script[step].tags {
            let name = &self.script[tag].name;
            if is_clock_operation(name) || TrackKind::from_name(name).is_some() {
                control = true;
            } else if !eq_ci(name, "at") && !eq_ci(name, "loop") {
                return false;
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
            if let Some(tag) = self.script[step]
                .tags
                .iter()
                .find(|&&id| eq_ci(&self.script[id].name, "at"))
            {
                return Err(RuntimeError::unsupported_clock(
                    &self.script[*tag].name,
                    self.script[step].line_number,
                ));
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
        self[lane].status = ExecutionStatus::SuspendedAtBeat;
        self.publish_content(lane, turn);
        if lane != ROOT {
            self[lane].status = ExecutionStatus::Ready;
            self[lane].presentation_id = 0;
            self[lane].payload = None;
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

    #[test]
    fn clock_instruction_returns_partial_turn_and_stops_advancing() {
        let script = crate::parse(": first\n#.ping.clock()\n: after").unwrap();
        let mut session = Sequencer::new(script);
        let first = session.start(None, None, None).unwrap();
        assert_eq!(first.outputs.len(), 1);
        let failure = session.step(None).unwrap_err();
        assert_eq!(failure.error.kind, RuntimeErrorKind::Unsupported);
        assert_eq!(failure.error.line, Some(2));
        assert_eq!(failure.turn.tag_dispatches.len(), 1);
        assert_eq!(
            failure.turn.diagnostics.last().unwrap().kind,
            TraceKind::Error
        );
        assert!(failure.turn.outputs.is_empty());
        assert_eq!(session.status(), ExecutionStatus::Error);
        assert!(session.step(None).unwrap().outputs.is_empty());
    }
}
