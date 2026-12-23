//! Session clocks and playhead entry gates.

#[cfg(feature = "snapshots")]
use super::saved_text::SavedText;
use super::{
    ClockResetRequest, ExecutionStatus, Lane, LaneId, OperationResult, PresentationToken,
    RuntimeError, Sequencer, TurnDelivery, TurnDeliveryKind, TurnResult, ROOT,
};
use crate::ast::{get_ci, StepId, TagId, TagValue};
use crate::validator::ClockKind;
use std::collections::BTreeMap;
#[cfg(feature = "snapshots")]
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct ClockSnapshot {
    pub clock_id: i64,
    pub name: Option<String>,
    pub source_name: Option<String>,
    pub owner_lane_id: String,
    pub is_external: bool,
    pub position: Option<f64>,
    pub declared_at_elapsed_seconds: f64,
    pub line_number: u32,
}

#[derive(Debug, Clone)]
pub struct LaneClockGate {
    pub lane_id: String,
    pub lane_name: String,
    pub token: PresentationToken,
    pub clock_name: Option<String>,
    pub clock_id: i64,
    pub source_name: Option<String>,
    pub clock_position: Option<f64>,
    pub position: f64,
    pub line_number: u32,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ClockId(pub(super) i64);

pub(super) struct Clock {
    pub(super) name: Option<String>,
    pub(super) source_name: Option<String>,
    pub(super) owner_lane_id: String,
    pub(super) position: f64,
    pub(super) declared_at: f64,
    pub(super) line: u32,
    #[cfg(feature = "snapshots")]
    pub(super) declaration: StepId,
    #[cfg(feature = "snapshots")]
    pub(super) declaration_tag_index: usize,
}

#[derive(Clone, Copy)]
pub(super) struct PendingClockGate {
    pub(super) clock: ClockId,
    pub(super) step: StepId,
    pub(super) position: f64,
}

#[derive(Default)]
pub(super) struct Clocks {
    // Monotonic IDs give the arena declaration order even after anonymous clocks are removed.
    pub(super) active: BTreeMap<ClockId, Clock>,
    pub(super) named: BTreeMap<String, ClockId>,
    pub(super) source_positions: BTreeMap<String, f64>,
    #[cfg(feature = "snapshots")]
    pub(super) unpaired_source_positions: HashMap<SavedText, f64>,
    pub(super) counter: i64,
    pub(super) elapsed: f64,
}

impl Clocks {
    fn read_position(&self, clock: &Clock) -> Option<f64> {
        match &clock.source_name {
            Some(source) => self.source_positions.get(source).copied(),
            None => Some(clock.position),
        }
    }

    fn publish_sample(&mut self, source: &str, position: Option<f64>) -> bool {
        match position {
            Some(position) => {
                self.source_positions.insert(source.into(), position) != Some(position)
            }
            None => self.source_positions.remove(source).is_some(),
        }
    }

    fn has_built_in(&self) -> bool {
        self.active
            .values()
            .any(|clock| clock.source_name.is_none())
    }

    fn has_external_source(&self, source: &str) -> bool {
        self.active
            .values()
            .any(|clock| clock.source_name.as_deref() == Some(source))
    }

    fn built_in(&self) -> impl Iterator<Item = &Clock> {
        self.active
            .values()
            .filter(|clock| clock.source_name.is_none())
    }

    pub(super) fn clear_active(&mut self) {
        self.active.clear();
        self.named.clear();
        self.source_positions.clear();
        #[cfg(feature = "snapshots")]
        self.unpaired_source_positions.clear();
    }
}

impl Lane {
    fn pending_clock_gate(&self) -> Option<PendingClockGate> {
        self.clock_gate
            .filter(|_| self.status == ExecutionStatus::WaitingForClock)
    }
}

impl Sequencer {
    pub fn elapsed_seconds(&self) -> f64 {
        self.clocks.elapsed
    }

    /// Observes each active clock in declaration order.
    pub fn get_clocks(&self) -> Vec<ClockSnapshot> {
        self.clocks
            .active
            .iter()
            .map(|(id, clock)| ClockSnapshot {
                clock_id: id.0,
                name: clock.name.clone(),
                source_name: clock.source_name.clone(),
                owner_lane_id: clock.owner_lane_id.clone(),
                is_external: clock.source_name.is_some(),
                position: self.clocks.read_position(clock),
                declared_at_elapsed_seconds: clock.declared_at,
                line_number: clock.line,
            })
            .collect()
    }

    /// Observes clock gates in playhead creation order.
    pub fn get_pending_clock_gates(&self) -> Vec<LaneClockGate> {
        self.active_lanes
            .iter()
            .filter_map(|&id| {
                let lane = &self[id];
                let gate = lane.pending_clock_gate()?;
                let clock = &self.clocks.active[&gate.clock];
                Some(LaneClockGate {
                    lane_id: lane.id.clone(),
                    lane_name: lane.name.as_str().to_owned(),
                    token: self.token_for(lane.presentation_id),
                    clock_name: clock.name.clone(),
                    clock_id: gate.clock.0,
                    source_name: clock.source_name.clone(),
                    clock_position: self.clocks.read_position(clock),
                    position: gate.position,
                    line_number: self.script[gate.step].line_number,
                })
            })
            .collect()
    }

    fn has_pending_clock_gate_for_built_in(&self) -> bool {
        self.active_lanes.iter().any(|&id| {
            self[id]
                .pending_clock_gate()
                .is_some_and(|gate| self.clocks.active[&gate.clock].source_name.is_none())
        })
    }

    fn has_pending_clock_gate_for_source(&self, source: &str) -> bool {
        self.active_lanes.iter().any(|&id| {
            self[id].pending_clock_gate().is_some_and(|gate| {
                self.clocks.active[&gate.clock].source_name.as_deref() == Some(source)
            })
        })
    }

    fn has_pending_clock_gate_for_clock(&self, clock: ClockId) -> bool {
        self.active_lanes.iter().any(|&id| {
            self[id]
                .pending_clock_gate()
                .is_some_and(|gate| gate.clock == clock)
        })
    }

    /// Advances built-in clocks and publishes an atomic batch of external source samples.
    /// A null sample clears its source. Omitted sources keep their latest sample.
    pub fn update_clocks(
        &mut self,
        delta: f64,
        source_positions: Option<&[(String, Option<f64>)]>,
        expected_session_id: &str,
    ) -> OperationResult {
        self.collect_turn(|session, turn| {
            if !session.accept_clock_input(expected_session_id, "UpdateClocks", turn) {
                return Ok(());
            }
            if delta < 0.0
                || !(session.clocks.elapsed + delta).is_finite()
                || session
                    .clocks
                    .built_in()
                    .any(|clock| !(clock.position + delta).is_finite())
            {
                return Err(RuntimeError::argument(
                    "deltaTime",
                    "Specified argument was out of the range of valid values.",
                ));
            }
            let samples = source_positions.unwrap_or_default();
            if samples.iter().any(|(source, position)| {
                source.is_empty() || position.is_some_and(|position| !position.is_finite())
            }) {
                return Err(RuntimeError::argument(
                    "sourcePositions",
                    "Source samples require non-empty names and finite values or null.",
                ));
            }
            session.run_lane_operation(ROOT, turn, 0, false, |session, _, _| {
                let mut clocks_changed = false;
                let mut gates_changed = false;
                let built_in_moved = delta > 0.0 && session.clocks.has_built_in();
                session.clocks.elapsed += delta;
                if built_in_moved {
                    for clock in session
                        .clocks
                        .active
                        .values_mut()
                        .filter(|clock| clock.source_name.is_none())
                    {
                        clock.position += delta;
                    }
                    clocks_changed = true;
                    gates_changed |= session.has_pending_clock_gate_for_built_in();
                }
                for (source, position) in samples {
                    if session.clocks.publish_sample(source, *position)
                        && session.clocks.has_external_source(source)
                    {
                        clocks_changed = true;
                        gates_changed |= session.has_pending_clock_gate_for_source(source);
                    }
                }
                if clocks_changed {
                    session.bump_clocks();
                }
                if gates_changed {
                    session.bump_pending_clock_gates();
                }
                Ok(())
            })
        })
    }

    pub fn publish_clock_position(
        &mut self,
        source: &str,
        position: f64,
        expected_session_id: &str,
    ) -> OperationResult {
        self.collect_turn(|session, turn| {
            if !session.accept_clock_input(expected_session_id, "PublishClockPosition", turn) {
                return Ok(());
            }
            if source.is_empty() {
                return Err(RuntimeError::argument(
                    "sourceName",
                    "A source name is required.",
                ));
            }
            if !position.is_finite() {
                return Err(RuntimeError::argument(
                    "position",
                    "Specified argument was out of the range of valid values.",
                ));
            }
            session.run_lane_operation(ROOT, turn, 0, false, |session, _, _| {
                if session.clocks.publish_sample(source, Some(position))
                    && session.clocks.has_external_source(source)
                {
                    session.bump_clocks();
                    if session.has_pending_clock_gate_for_source(source) {
                        session.bump_pending_clock_gates();
                    }
                }
                Ok(())
            })
        })
    }

    fn accept_clock_input(&self, session_id: &str, operation: &str, turn: &mut TurnResult) -> bool {
        if !session_id.is_empty()
            && session_id == self.session_id
            && !matches!(
                self.status(),
                ExecutionStatus::Completed | ExecutionStatus::Error
            )
        {
            return true;
        }
        self.ignore_input(
            turn,
            operation,
            &PresentationToken {
                session_id: Some(session_id.into()),
                presentation_id: 0,
            },
        );
        false
    }

    fn find_clock(
        &self,
        lane: LaneId,
        name: Option<&str>,
        line: u32,
    ) -> Result<ClockId, RuntimeError> {
        let clock = match name {
            Some(name) => self.clocks.named.get(name).copied(),
            None => self[lane].default_clock,
        };
        clock.ok_or_else(|| {
            let message = match name {
                Some(name) => format!("Clock '{name}' has not been created. Execute .clock(name=\"{name}\") before referencing it."),
                None => "This playhead has no default clock. Create an anonymous .clock() or select .defaultClock(name=...) first.".into(),
            };
            RuntimeError::execution(message).with_location(line, 1)
        })
    }

    pub(super) fn apply_clock_operation(
        &mut self,
        lane: LaneId,
        step: StepId,
        tag_index: usize,
        kind: ClockKind,
        turn: &mut TurnResult,
    ) -> Result<(), RuntimeError> {
        let line = self.script[step].line_number;
        let tag = self.script[step].tags[tag_index];
        let name = self.clock_tag_string(tag, "name").map(str::to_owned);
        match kind {
            ClockKind::Select => {
                let clock = self
                    .find_clock(lane, name.as_deref(), line)
                    .inspect_err(|_| self[lane].status = ExecutionStatus::Error)?;
                self.select_default_clock(lane, clock);
            }
            ClockKind::Reset => {
                let id = self
                    .find_clock(lane, name.as_deref(), line)
                    .inspect_err(|_| self[lane].status = ExecutionStatus::Error)?;
                let source = self
                    .clocks
                    .active
                    .get(&id)
                    .expect("active clock")
                    .source_name
                    .clone();
                if let Some(source) = source {
                    if self.clocks.source_positions.remove(&source).is_some() {
                        self.bump_clocks();
                        if self.has_pending_clock_gate_for_source(&source) {
                            self.bump_pending_clock_gates();
                        }
                    }
                    turn.deliveries.push(TurnDelivery {
                        kind: TurnDeliveryKind::ClockReset,
                        index: turn.clock_reset_requests.len(),
                    });
                    turn.clock_reset_requests.push(ClockResetRequest {
                        session_id: self.session_id.clone(),
                        source_name: source,
                        clock_id: id.0,
                        line_number: line,
                    });
                } else {
                    let clock = self.clocks.active.get_mut(&id).expect("active clock");
                    if clock.position != 0.0 {
                        clock.position = 0.0;
                        self.bump_clocks();
                        if self.has_pending_clock_gate_for_clock(id) {
                            self.bump_pending_clock_gates();
                        }
                    }
                }
            }
            ClockKind::Declare => {
                if name
                    .as_ref()
                    .is_some_and(|name| self.clocks.named.contains_key(name))
                {
                    return Ok(());
                }
                let source_name = self
                    .clock_tag_string(tag, "source")
                    .filter(|source| !source.is_empty())
                    .map(str::to_owned);
                let owner_lane_id = self[lane].id.clone();
                self.clocks.counter = self.clocks.counter.wrapping_add(1);
                let id = ClockId(self.clocks.counter);
                self.clocks.active.insert(
                    id,
                    Clock {
                        name: name.clone(),
                        source_name,
                        owner_lane_id,
                        position: 0.0,
                        declared_at: self.clocks.elapsed,
                        line,
                        #[cfg(feature = "snapshots")]
                        declaration: step,
                        #[cfg(feature = "snapshots")]
                        declaration_tag_index: tag_index,
                    },
                );
                if let Some(name) = name {
                    self.clocks.named.insert(name, id);
                } else {
                    self.select_default_clock(lane, id);
                }
                self.bump_clocks();
            }
        }
        Ok(())
    }

    pub(super) fn clock_tag_string(&self, tag: TagId, key: &str) -> Option<&str> {
        match get_ci(&self.script[tag].named_args, key) {
            Some(TagValue::String(value)) => Some(value),
            _ => None,
        }
    }

    fn select_default_clock(&mut self, lane: LaneId, clock: ClockId) {
        if self[lane].default_clock != Some(clock) {
            self.release_default_clock(lane);
            self[lane].default_clock = Some(clock);
        }
    }

    fn release_default_clock(&mut self, lane: LaneId) {
        if let Some(id) = self[lane]
            .default_clock
            .take()
            .filter(|id| self.clocks.active[id].name.is_none())
        {
            self.clocks.active.remove(&id);
            self.bump_clocks();
        }
    }

    pub(super) fn release_lane_clocks(&mut self, lane: LaneId) {
        self.release_default_clock(lane);
        if self[lane].clock_gate.take().is_some() {
            self.bump_pending_clock_gates();
        }
    }

    pub(super) fn try_wait_for_clock(
        &mut self,
        lane: LaneId,
        step: StepId,
    ) -> Result<bool, RuntimeError> {
        let Some((name, position)) = self.clock_anchor(step)? else {
            return Ok(false);
        };
        let clock = self
            .find_clock(lane, name, self.script[step].line_number)
            .inspect_err(|_| self[lane].status = ExecutionStatus::Error)?;
        if self
            .clocks
            .read_position(&self.clocks.active[&clock])
            .is_some_and(|sample| sample >= position)
        {
            return Ok(false);
        }
        self[lane].clock_gate = Some(PendingClockGate {
            clock,
            step,
            position,
        });
        self[lane].presentation_id = self.next_presentation_id();
        self[lane].status = ExecutionStatus::WaitingForClock;
        self.bump_pending_clock_gates();
        Ok(true)
    }

    pub(super) fn clock_anchor(
        &self,
        step: StepId,
    ) -> Result<Option<(Option<&str>, f64)>, RuntimeError> {
        let Some(tag) = self.beat_controls.anchor(step) else {
            return Ok(None);
        };
        let line = self.script[step].line_number;
        let position = get_ci(&self.script[tag].named_args, "value")
            .and_then(TagValue::number)
            .ok_or_else(|| {
                RuntimeError::execution(format!(".{} requires 'value'.", self.script[tag].name))
                    .with_location(line, 1)
            })?;
        Ok(Some((self.clock_tag_string(tag, "clock"), position)))
    }

    pub(super) fn release_clock_gates(
        &mut self,
        turn: &mut TurnResult,
    ) -> Result<bool, RuntimeError> {
        if !self
            .active_lanes
            .iter()
            .any(|&lane| self[lane].clock_gate.is_some())
        {
            return Ok(false);
        }
        let mut released = false;
        for lane in self.active_lanes.clone() {
            let Some(gate) = self.lanes[lane.0]
                .as_ref()
                .and_then(Lane::pending_clock_gate)
            else {
                continue;
            };
            // Earlier beats can reset a shared source or stop a later playhead during this sweep.
            let sample = self.clocks.read_position(&self.clocks.active[&gate.clock]);
            if !sample.is_some_and(|sample| sample >= gate.position) {
                continue;
            }
            self.operation_lane = lane;
            self[lane].clock_gate = None;
            self.bump_pending_clock_gates();
            released = true;
            if !self.process_beat_step(lane, gate.step, false, turn)? {
                self.ready_lanes.push_back(lane);
            }
        }
        Ok(released)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gate_release_observes_an_earlier_lanes_reset_of_its_source() {
        let script = crate::parse(
            "#.clock(name=timer).clock(name=a, source=view).clock(name=b, source=view)\n\
             #.track(source=Reset, name=reset).track(source=Wait, name=wait)\n\
             : main\n\
             === Reset ===\n  #.at(1, clock=timer).resetClock(a)\n\
             === Wait ===\n  : visible .at(20, clock=b)",
        )
        .unwrap();
        let mut session = Sequencer::new(script);
        session.start(None, None, None).unwrap();
        let session_id = session.current_session_id().to_owned();
        let turn = session
            .update_clocks(1.0, Some(&[("view".into(), Some(20.0))]), &session_id)
            .unwrap();

        let [reset] = turn.clock_reset_requests.as_slice() else {
            panic!("expected one external reset");
        };
        assert_eq!(reset.source_name, "view");
        let gates = session.get_pending_clock_gates();
        let [gate] = gates.as_slice() else {
            panic!("expected one remaining gate");
        };
        assert_eq!(gate.lane_name, "wait");
        assert_eq!(gate.clock_position, None);

        session
            .publish_clock_position("view", 20.0, &session_id)
            .unwrap();
        assert!(session.get_pending_clock_gates().is_empty());
    }
}
