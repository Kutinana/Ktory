//! Versioned session saves at settled output boundaries.

use super::clocks::{Clock, ClockId, Clocks, PendingClockGate};
use super::conditions::{evaluation_branches, EvaluationRequest, PendingEvaluation};
use super::flow::{ActiveLoop, AdvanceBudget, AdvanceContinuation, CallFrame, ResumePosition};
use super::saved_text::SavedText;
use super::snapshot_json::{number, optional, read, write, SnapshotJson, LONG_MAX};
use super::snapshot_migration::Migration;
use super::snapshot_script::{Location, SnapshotScript};
use super::{
    AutoPolicyData, CallFrameType, ChoicePayload, ExecutionStatus, Lane, LaneId,
    LanguageRefreshChange, RetainedOutput, RuntimeAutoPolicy, RuntimeError, Sequencer,
    StoryOutputKind, TextPayload, TurnResult, ROOT,
};
use crate::ast::{BlockId, Script, StepId, StepKind};
use crate::dotnet::eq_ci;
use crate::json::Json;
use crate::validator::{ClockKind, TrackKind};
use std::collections::{HashMap, HashSet};

const VERSION: i64 = 1;

enum RestorePolicy<'a> {
    Structural,
    Release(Option<&'a str>),
}

/// The result of restoring an execution state with the currently loaded script.
#[derive(Debug)]
pub struct SnapshotRestoreResult {
    pub script_changed: bool,
    pub turn: TurnResult,
}

impl Sequencer {
    /// Exports the current execution state at a settled beat or choice boundary.
    pub fn export_snapshot(&self) -> Result<String, RuntimeError> {
        if self.session_id.is_empty()
            || (self.pending_evaluation.is_none()
                && (!self.ready_lanes.is_empty()
                    || !can_snapshot(&self[ROOT], self.retained.iter().any(Option::is_some))))
        {
            return Err(RuntimeError::control_flow(
                "A session snapshot requires an emitted beat or a pending choice.",
            ));
        }

        let script = self.snapshot_script();
        let mut visited_items = Vec::new();
        let mut other_ids = Vec::new();
        for (index, id) in self.visited_item_ids.iter().enumerate() {
            if let Some(raw) = self.unpaired_visited_ids.get(&index) {
                other_ids.push(raw.clone());
            } else if let Some(items) = script.items_with_id(id) {
                visited_items.extend_from_slice(items);
            } else {
                other_ids.push(SavedText::from(id.as_str()));
            }
        }
        visited_items.sort_unstable_by_key(|&item| script.item_order(item));
        visited_items.dedup();
        let visited = visited_items
            .into_iter()
            .map(|item| script.reference(Some(Location::Item(item))))
            .collect::<Result<_, _>>()?;
        other_ids.sort_by(|a, b| a.units().cmp(b.units()));

        let lanes = self
            .active_lanes
            .iter()
            .map(|&id| self.save_lane(&script, &self[id]))
            .collect::<Result<_, _>>()?;
        let named_tracks = self
            .named_tracks
            .iter()
            .map(|(name, lane)| {
                Json::object([
                    ("name", name.to_json()),
                    ("lane", optional(lane.map(|lane| self[lane].id.as_str()))),
                ])
            })
            .collect();
        let clocks = self
            .clocks
            .active
            .iter()
            .map(|(&id, clock)| save_clock(&script, id, clock))
            .collect::<Result<_, _>>()?;
        let mut sources: Vec<_> = self
            .clocks
            .source_positions
            .iter()
            .map(|(source, &position)| (SavedText::from(source.as_str()), position))
            .chain(
                self.clocks
                    .unpaired_source_positions
                    .iter()
                    .map(|(source, &position)| (source.clone(), position)),
            )
            .collect();
        sources.sort_by(|(a, _), (b, _)| a.units().cmp(b.units()));
        let source_positions = sources
            .into_iter()
            .map(|(source, position)| {
                Json::object([("source", source.to_json()), ("position", number(position))])
            })
            .collect();
        let released_main = self
            .released_main_output
            .as_ref()
            .filter(|token| token.session_id() == self.current_session_id())
            .map_or(0, |token| token.presentation_id);
        let retained = self
            .retained
            .iter()
            .flatten()
            .map(|output| {
                let lane = &self[output.lane];
                Ok(Json::object([
                    ("lane", lane.id.as_str().into()),
                    ("name", lane.name.to_json()),
                    ("step", script.reference(Some(Location::Step(output.step)))?),
                    (
                        "payload",
                        self.save_payload(Some(self.retained_payload(output))),
                    ),
                ]))
            })
            .collect::<Result<_, RuntimeError>>()?;

        let has_conditions = self.flow_targets.has_conditions;
        let mut saved = Json::object([
            ("version", VERSION.into()),
            (
                "scriptFingerprint",
                self.snapshot_metadata.fingerprint(&self.script).into(),
            ),
            ("presentationCounter", self.presentation_counter.into()),
            ("trackCounter", self.lane_counter.into()),
            ("clockCounter", self.clocks.counter.into()),
            ("outputSequence", self.output_sequence.into()),
            ("elapsedSeconds", number(self.clocks.elapsed)),
            ("lanes", Json::Array(lanes)),
            ("namedTracks", Json::Array(named_tracks)),
            ("clocks", Json::Array(clocks)),
            ("sourcePositions", Json::Array(source_positions)),
            ("visited", Json::Array(visited)),
            (
                "otherVisitedIds",
                Json::Array(other_ids.iter().map(SavedText::to_json).collect()),
            ),
            ("releasedMain", released_main.into()),
            ("retained", Json::Array(retained)),
        ]);
        if has_conditions {
            let Json::Object(fields) = &mut saved else {
                unreachable!()
            };
            fields.push((
                "evaluationCounter".into(),
                self.conditions.evaluation_counter.into(),
            ));
            fields.push((
                "pendingEvaluation".into(),
                self.save_pending_evaluation(&script)?,
            ));
        }
        Ok(write(&saved))
    }

    fn save_pending_evaluation(&self, script: &SnapshotScript<'_>) -> Result<Json, RuntimeError> {
        let Some(pending) = &self.pending_evaluation else {
            return Ok(Json::Null);
        };
        let continuation = &pending.continuation;
        let budget = &continuation.budget;
        let recent = budget
            .recent_path
            .iter()
            .map(|position| {
                if let Some((block, step)) = position {
                    let mut fields = vec![
                        ("block", self.script[*block].label.as_str().into()),
                        ("step", script.reference(Some(Location::Step(*step)))?),
                    ];
                    if let Some(file) = self.script.block_file_path(*block) {
                        fields.push(("filePath", file.into()));
                    }
                    Ok(Json::Object(
                        fields
                            .into_iter()
                            .map(|(key, value)| (key.into(), value))
                            .collect(),
                    ))
                } else {
                    Ok(Json::Null)
                }
            })
            .collect::<Result<_, RuntimeError>>()?;
        Ok(Json::object([
            ("lane", self[pending.lane].id.as_str().into()),
            (
                "step",
                script.reference(Some(Location::Step(continuation.step)))?,
            ),
            (
                "values",
                Json::Array(continuation.values.iter().copied().map(optional).collect()),
            ),
            ("batchInstructions", pending.batch_instructions.into()),
            ("startingSession", pending.starting_session.into()),
            (
                "previousStatus",
                format!("{:?}", pending.previous_status).into(),
            ),
            ("instructions", budget.instructions.into()),
            ("recent", Json::Array(recent)),
            ("nextRecent", budget.next_path_index.into()),
            (
                "ready",
                Json::Array(
                    self.ready_lanes
                        .iter()
                        .map(|&lane| self[lane].id.as_str().into())
                        .collect(),
                ),
            ),
        ]))
    }

    /// Restores execution and re-delivers current outputs without running the script.
    pub fn restore_snapshot(
        &mut self,
        snapshot: &str,
    ) -> Result<SnapshotRestoreResult, RuntimeError> {
        self.restore_with_policy(snapshot, RestorePolicy::Structural)
    }

    /// Restore a game save. A changed script requires a verified release map.
    /// Missing mappings never fall through to v1 structural restoration.
    pub fn restore_release_snapshot(
        &mut self,
        snapshot: &str,
        migration: Option<&str>,
    ) -> Result<SnapshotRestoreResult, RuntimeError> {
        self.restore_with_policy(snapshot, RestorePolicy::Release(migration))
    }

    fn restore_with_policy(
        &mut self,
        snapshot: &str,
        policy: RestorePolicy<'_>,
    ) -> Result<SnapshotRestoreResult, RuntimeError> {
        let json = read(snapshot)?;
        let data = SnapshotJson::root(&json);
        let version = data.field("version")?;
        let saved_version = version.long(0, LONG_MAX)?;
        if saved_version != VERSION {
            return Err(version.error(format!(
                "unsupported version {saved_version}; this runtime supports version {VERSION}"
            )));
        }
        let fingerprint = data.field("scriptFingerprint")?;
        let hash = fingerprint.string()?;
        if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err(fingerprint.error("expected a SHA-256 fingerprint"));
        }
        let mut script = self.snapshot_script();
        let target = self.script_fingerprint();
        let script_changed = !hash.eq_ignore_ascii_case(target);
        if script_changed {
            if let RestorePolicy::Release(map) = policy {
                let map = map.ok_or_else(|| {
                    fingerprint.error(format!("no release migration from {hash} to {target}"))
                })?;
                script.migration = Some(Migration::read(map, hash, target)?);
            }
        }
        // Build and validate the replacement before changing the running session.
        let restored = self.load_snapshot_state(&script, &data, script_changed)?;
        let turn = self.install_snapshot(restored);
        Ok(SnapshotRestoreResult {
            script_changed,
            turn,
        })
    }

    fn snapshot_script(&self) -> SnapshotScript<'_> {
        SnapshotScript::new(&self.script, &self.flow_targets, &self.snapshot_metadata)
    }

    fn save_lane(&self, script: &SnapshotScript<'_>, lane: &Lane) -> Result<Json, RuntimeError> {
        let flow = &lane.flow;
        let choice = match (&lane.choice, flow.step.map(|step| &self.script[step].kind)) {
            (Some(choice), Some(StepKind::Container { items, .. })) => {
                let entries = choice.options.iter().zip(items).map(|(option, &item)| {
                    Ok(Json::object([
                        ("item", script.reference(Some(Location::Item(item)))?),
                        ("consumed", option.is_consumed.into()),
                        ("selectable", option.can_select.into()),
                    ]))
                });
                Json::Array(entries.collect::<Result<_, RuntimeError>>()?)
            }
            _ => Json::Null,
        };
        let calls = flow
            .calls
            .iter()
            .map(|frame| self.save_frame(script, frame))
            .collect::<Result<_, _>>()?;
        let loops = flow
            .loops
            .iter()
            .map(|entry| {
                Ok(Json::object([
                    (
                        "target",
                        script.reference(Some(Location::Step(entry.step)))?,
                    ),
                    ("iteration", entry.iteration.into()),
                    ("limit", entry.limit.into()),
                    ("resume", self.save_frame(script, &entry.resume)?),
                    ("callDepth", entry.call_depth.into()),
                ]))
            })
            .collect::<Result<_, RuntimeError>>()?;
        Ok(Json::object([
            ("id", lane.id.as_str().into()),
            ("name", lane.name.to_json()),
            ("status", format!("{:?}", lane.status).into()),
            ("cursor", script.cursor(flow.steps, flow.index)?),
            ("step", script.reference(flow.step.map(Location::Step))?),
            ("presentation", lane.presentation_id.into()),
            ("auto", self.save_runtime_auto(lane.auto_policy)),
            ("payload", self.save_payload(lane.payload.as_ref())),
            ("choice", choice),
            ("calls", Json::Array(calls)),
            ("loops", Json::Array(loops)),
            (
                "defaultClock",
                optional(lane.default_clock.map(|clock| clock.0)),
            ),
            (
                "pendingClock",
                optional(lane.clock_gate.map(|gate| gate.clock.0)),
            ),
            (
                "pendingClockStep",
                script.reference(lane.clock_gate.map(|gate| Location::Step(gate.step)))?,
            ),
            (
                "pendingTrack",
                optional(lane.pending_track.map(|lane| self[lane].id.as_str())),
            ),
            (
                "pendingTrackStep",
                script.reference(lane.pending_track_step.map(Location::Step))?,
            ),
            ("nextTag", lane.pending_tag_index.into()),
        ]))
    }

    /// Full observer view of Main's return cursors and active lexical AUTO scope.
    pub fn main_execution_context(&self) -> Result<Json, RuntimeError> {
        let calls = &self[ROOT].flow.calls;
        let frames = if calls.is_empty() {
            Vec::new()
        } else {
            let script = self.snapshot_script();
            calls
                .iter()
                .map(|frame| self.save_frame(&script, frame))
                .collect::<Result<_, _>>()?
        };
        Ok(Json::object([
            ("calls", Json::Array(frames)),
            ("auto", self.save_runtime_auto(self[ROOT].auto_policy)),
        ]))
    }

    fn save_frame(
        &self,
        script: &SnapshotScript<'_>,
        frame: &CallFrame,
    ) -> Result<Json, RuntimeError> {
        Ok(Json::object([
            (
                "cursor",
                script.cursor(frame.resume.steps, frame.resume.index)?,
            ),
            ("type", format!("{:?}", frame.frame_type).into()),
            ("loopDepth", frame.loop_depth.into()),
            (
                "container",
                script.reference(frame.source_container.map(Location::Step))?,
            ),
            ("returnToContainer", frame.return_to_container.into()),
            ("auto", self.save_runtime_auto(frame.resume.auto_policy)),
        ]))
    }

    fn save_runtime_auto(&self, auto: Option<RuntimeAutoPolicy>) -> Json {
        auto.map_or(Json::Null, |auto| {
            let mut saved = save_auto(
                auto.data,
                auto.scope.map(|block| self.script[block].label.as_str()),
            );
            if let (Some(file), Json::Object(fields)) = (
                auto.scope
                    .and_then(|block| self.script.block_file_path(block)),
                &mut saved,
            ) {
                fields.push(("filePath".into(), file.into()));
            }
            saved
        })
    }

    fn load_snapshot_state(
        &self,
        script: &SnapshotScript<'_>,
        data: &SnapshotJson<'_>,
        script_changed: bool,
    ) -> Result<SnapshotState, RuntimeError> {
        let pending = data
            .find_field("pendingEvaluation")?
            .filter(|pending| !pending.is_null());
        if let Some(pending) = &pending {
            if script_changed {
                return Err(pending.error("the script changed while an evaluation was pending"));
            }
        }
        let min_counter = i64::from(pending.is_none());
        let mut state = SnapshotState {
            presentation_counter: data
                .field("presentationCounter")?
                .long(min_counter, LONG_MAX)?,
            track_counter: data.field("trackCounter")?.long(0, LONG_MAX)?,
            clocks: Clocks {
                counter: data.field("clockCounter")?.long(0, LONG_MAX)?,
                ..Clocks::default()
            },
            output_sequence: data.field("outputSequence")?.long(min_counter, LONG_MAX)?,
            evaluation_counter: data
                .find_field("evaluationCounter")?
                .map(|value| value.long(0, LONG_MAX))
                .transpose()?
                .unwrap_or_default(),
            ..SnapshotState::default()
        };
        state.clocks.elapsed = non_negative(&data.field("elapsedSeconds")?)?;
        let mut clock_ids = Vec::new();
        for value in data.field("clocks")?.elements()? {
            let (id, clock) = self.load_clock(script, &value, &state)?;
            if state.clocks.active.contains_key(&id)
                || clock
                    .name
                    .as_ref()
                    .is_some_and(|name| state.clocks.named.contains_key(name))
            {
                return Err(value.error("duplicate clock ID or name"));
            }
            if let Some(name) = &clock.name {
                state.clocks.named.insert(name.clone(), id);
            }
            state.clocks.active.insert(id, clock);
            clock_ids.push(id);
        }

        let lanes = data.field("lanes")?.elements()?;
        for value in &lanes {
            let lane = self.load_lane(script, value, &mut state, pending.is_some())?;
            if (lane.id == "root") != state.lanes.is_empty()
                || state.lane_ids.contains_key(&lane.id)
            {
                return Err(value.error("expected Main first and unique playhead IDs"));
            }
            state
                .lane_ids
                .insert(lane.id.clone(), LaneId(state.lanes.len()));
            state.lanes.push(lane);
        }
        state.active_count = state.lanes.len();
        if state.active_count == 0 {
            return Err(data.error("missing the Main playhead"));
        }

        let waiting_track = lanes[0].field("pendingTrack")?;
        if state.lanes[0].status == ExecutionStatus::WaitingForTrack {
            let track = state.find_lane(&waiting_track)?;
            self.load_track_wait(script, &lanes[0], &mut state, Some(track))?;
        } else if !waiting_track.is_null() {
            return Err(waiting_track.error("Main is not waiting for a track"));
        } else if state.lanes[0].status == ExecutionStatus::Ready
            && !lanes[0].field("pendingTrackStep")?.is_null()
        {
            self.load_track_wait(script, &lanes[0], &mut state, None)?;
        }

        let mut named = HashMap::new();
        for value in data.field("namedTracks")?.elements()? {
            let name = SavedText::read(&value.field("name")?)?;
            let reference = value.field("lane")?;
            let lane = if reference.is_null() {
                None
            } else {
                Some(state.find_lane(&reference)?)
            };
            if name.is_empty()
                || lane.is_some_and(|id| state.lanes[id.0].name != name)
                || named.insert(name.clone(), lane).is_some()
            {
                return Err(value.error(format!(
                    "invalid or duplicate named track '{}'",
                    name.as_str()
                )));
            }
            state.named_tracks.push((name, lane));
        }
        for (i, lane) in state.lanes.iter().enumerate().skip(1) {
            if !lane.name.is_empty() && named.get(&lane.name).copied().flatten() != Some(LaneId(i))
            {
                return Err(data.error(format!(
                    "missing named-track record for '{}'",
                    lane.name.as_str()
                )));
            }
        }
        for id in clock_ids {
            let clock = &state.clocks.active[&id];
            if clock.name.is_none()
                && state
                    .lane_ids
                    .get(&clock.owner_lane_id)
                    .is_none_or(|owner| state.lanes[owner.0].default_clock != Some(id))
            {
                return Err(data.error(format!("anonymous clock {} has no owning playhead", id.0)));
            }
        }

        for value in data.field("sourcePositions")?.elements()? {
            let source = SavedText::read(&value.field("source")?)?;
            if source.is_empty() {
                return Err(value.error("empty or duplicate clock source name"));
            }
            let position = value.field("position")?.double()?;
            let previous = if source.is_unpaired() {
                state
                    .clocks
                    .unpaired_source_positions
                    .insert(source, position)
            } else {
                state
                    .clocks
                    .source_positions
                    .insert(source.into_string(), position)
            };
            if previous.is_some() {
                return Err(value.error("empty or duplicate clock source name"));
            }
        }
        let mut seen = HashSet::new();
        let mut visit = |id: SavedText| {
            if seen.insert(id.ignore_case_key()) {
                state.visited.push(id);
            }
        };
        for value in data.field("visited")?.elements()? {
            visit(self.script[script.require_item(&value)?].id.clone().into());
        }
        for value in data.field("otherVisitedIds")?.elements()? {
            let id = SavedText::read(&value)?;
            if script.migration.is_some()
                && !id.is_unpaired()
                && script.items_with_id(id.as_str()).is_some()
            {
                return Err(value.error("unmapped visited ID would consume a different option"));
            }
            visit(id);
        }

        state.released_main = data
            .field("releasedMain")?
            .long(0, state.presentation_counter)?;
        let mut retained_lanes = HashSet::new();
        for value in data.field("retained")?.elements()? {
            let retained = self.load_retained(script, &value, &mut state)?;
            if !retained_lanes.insert(state.lanes[retained.lane.0].id.clone()) {
                return Err(value.error("duplicate retained playhead"));
            }
            state.retained.push(retained);
        }
        if let Some(pending) = pending {
            state.pending_evaluation =
                Some(self.load_pending_evaluation(script, &pending, &mut state)?);
        } else if !can_snapshot(&state.lanes[0], !state.retained.is_empty()) {
            return Err(data.error("no emitted beat or pending choice at the saved boundary"));
        }
        if state.delivery_count() > state.output_sequence {
            return Err(data.error("output sequence is smaller than the retained output count"));
        }
        Ok(state)
    }

    fn load_pending_evaluation(
        &self,
        script: &SnapshotScript<'_>,
        value: &SnapshotJson<'_>,
        state: &mut SnapshotState,
    ) -> Result<PendingEvaluation, RuntimeError> {
        let lane = state.find_lane(&value.field("lane")?)?;
        let step = script.require_step(&value.field("step")?, |kind| {
            matches!(
                kind,
                StepKind::Conditional { .. } | StepKind::Container { .. }
            )
        })?;
        if state.lanes[lane.0].flow.step != Some(step)
            || state.lanes[lane.0].status != ExecutionStatus::WaitingForEvaluation
            || state.lanes.iter().enumerate().any(|(i, active)| {
                i != lane.0 && active.status == ExecutionStatus::WaitingForEvaluation
            })
        {
            return Err(value.error("the pending evaluation does not match the playhead"));
        }
        let mut queued = HashSet::new();
        for id in value.field("ready")?.elements()? {
            let other = state.find_lane(&id)?;
            if !queued.insert(other) || state.lanes[other.0].status != ExecutionStatus::Ready {
                return Err(id.error("duplicate or non-ready queued playhead"));
            }
            state.ready_lanes.push(other);
        }
        if state
            .lanes
            .iter()
            .enumerate()
            .any(|(i, lane)| lane.status == ExecutionStatus::Ready && !queued.contains(&LaneId(i)))
        {
            return Err(value.error("a ready playhead is missing from the queue"));
        }

        let fields = value.field("values")?.elements()?;
        let branches = evaluation_branches(&self.script, step);
        if fields.len() != branches.len() {
            return Err(value.error("the pending values do not match the conditional group"));
        }
        let unknown = fields.iter().filter(|field| field.is_null()).count() as i64;
        if unknown == 0 || unknown > state.evaluation_counter {
            return Err(value.error("invalid pending evaluation request count"));
        }
        let mut request_id = state.evaluation_counter - unknown;
        let mut requests = Vec::with_capacity(unknown as usize);
        let mut values = Vec::with_capacity(fields.len());
        for (field, (group, index)) in fields.iter().zip(branches) {
            let branch = &self.script[group].conditional_branches()[index];
            if field.is_null() {
                let Some(expression) = branch.expression.clone() else {
                    return Err(field.error("an unconditional branch cannot need evaluation"));
                };
                request_id += 1;
                requests.push(EvaluationRequest {
                    request_id,
                    session_id: String::new(),
                    expression,
                    line_number: branch.line_number,
                    column_number: branch.column_number,
                });
                values.push(None);
            } else {
                let result = field.bool()?;
                if branch.expression.is_none() && !result {
                    return Err(field.error("an unconditional branch must be true"));
                }
                values.push(Some(result));
            }
        }
        let mut budget = AdvanceBudget {
            instructions: value.field("instructions")?.long(1, LONG_MAX)?,
            ..AdvanceBudget::default()
        };
        let recent = value.field("recent")?.elements()?;
        if recent.len() != budget.recent_path.len() {
            return Err(value.error("invalid recent instruction path"));
        }
        for (position, entry) in budget.recent_path.iter_mut().zip(recent) {
            if entry.is_null() {
                continue;
            }
            let block_field = entry.field("block")?;
            let file = entry
                .find_field("filePath")?
                .map(|value| value.string())
                .transpose()?;
            let block = self
                .find_section(block_field.string()?, file)
                .ok_or_else(|| block_field.error("the recent instruction section was not found"))?;
            let step = script.require_step(&entry.field("step")?, |_| true)?;
            *position = Some((block, step));
        }
        budget.next_path_index = value
            .field("nextRecent")?
            .int(0, budget.recent_path.len() as i32 - 1)? as usize;
        let previous_status = match value.field("previousStatus")?.string()? {
            "Ready" => ExecutionStatus::Ready,
            "SuspendedAtBeat" if lane == ROOT => ExecutionStatus::SuspendedAtBeat,
            "AwaitingChoice" if lane == ROOT => ExecutionStatus::AwaitingChoice,
            _ => return Err(value.error("invalid status before condition evaluation")),
        };
        Ok(PendingEvaluation {
            lane,
            requests,
            continuation: AdvanceContinuation {
                budget,
                step,
                values,
            },
            batch_instructions: value.field("batchInstructions")?.long(1, LONG_MAX)?,
            starting_session: value.field("startingSession")?.bool()?,
            previous_status,
        })
    }

    fn load_lane(
        &self,
        script: &SnapshotScript<'_>,
        value: &SnapshotJson<'_>,
        state: &mut SnapshotState,
        evaluation_pending: bool,
    ) -> Result<Lane, RuntimeError> {
        let cursor = script.resolve_cursor(&value.field("cursor")?)?;
        let id = load_lane_id(&value.field("id")?, state.track_counter)?;
        let step = script.resolve_step(&value.field("step")?, |_| true)?;
        let is_main = id == "root";
        let mut lane = Lane::new(
            cursor.block,
            id.into(),
            SavedText::read(&value.field("name")?)?,
        );
        lane.flow.steps = cursor.steps;
        lane.flow.index = cursor.index;
        lane.flow.step = step;
        lane.presentation_id = value
            .field("presentation")?
            .long(0, state.presentation_counter)?;
        lane.default_clock = state.find_clock(&value.field("defaultClock")?)?;
        let pending_clock = state.find_clock(&value.field("pendingClock")?)?;
        let pending_clock_step =
            script.resolve_step(&value.field("pendingClockStep")?, |_| true)?;
        lane.auto_policy = self.load_auto(&value.field("auto")?)?;

        if step.is_some_and(|step| !precedes(&self.script, cursor, step)) {
            return Err(value.field("step")?.error(format!(
                "the current step does not precede the cursor in section '{}'",
                self.script[cursor.block].label
            )));
        }
        lane.status = match value.field("status")?.string()? {
            "SuspendedAtBeat" if is_main => ExecutionStatus::SuspendedAtBeat,
            "AwaitingChoice" if is_main => ExecutionStatus::AwaitingChoice,
            "WaitingForTrack" if is_main => ExecutionStatus::WaitingForTrack,
            "WaitingForClock" => ExecutionStatus::WaitingForClock,
            "WaitingForEvaluation" if evaluation_pending => ExecutionStatus::WaitingForEvaluation,
            "Ready" if evaluation_pending => ExecutionStatus::Ready,
            _ => return Err(value.error(format!("unsupported status for playhead '{id}'"))),
        };
        if step.is_none() && (lane.status != ExecutionStatus::Ready || cursor.index != 0) {
            return Err(value.field("step")?.error("missing current step"));
        }
        let invalid_clock_owner = lane
            .default_clock
            .map(|clock| &state.clocks.active[&clock])
            .is_some_and(|clock| clock.name.is_none() && clock.owner_lane_id != id);
        if (is_main && !lane.name.matches("root")) || invalid_clock_owner {
            return Err(value.error("invalid playhead name or default clock owner"));
        }

        let payload = value.field("payload")?;
        let choice = value.field("choice")?;
        let pending_track_step = value.field("pendingTrackStep")?;
        let next_tag = value.field("nextTag")?.int(0, i32::MAX)?;
        if !matches!(
            lane.status,
            ExecutionStatus::WaitingForTrack | ExecutionStatus::Ready
        ) && (!pending_track_step.is_null()
            || next_tag != 0
            || !value.field("pendingTrack")?.is_null())
        {
            return Err(value.error("unexpected pending track position"));
        }
        if lane.status != ExecutionStatus::WaitingForClock
            && (pending_clock.is_some() || pending_clock_step.is_some())
        {
            return Err(value.error("unexpected clock gate"));
        }
        if lane.status == ExecutionStatus::Ready
            && (pending_track_step.is_null() != (next_tag == 0)
                || (!is_main && !pending_track_step.is_null())
                || !value.field("pendingTrack")?.is_null())
        {
            return Err(value.error("unexpected ready track position"));
        }
        let presentation = lane.presentation_id;
        let valid_presentation = if matches!(
            lane.status,
            ExecutionStatus::WaitingForTrack
                | ExecutionStatus::WaitingForEvaluation
                | ExecutionStatus::Ready
        ) {
            presentation == 0
        } else {
            state.presentation_ids.insert(presentation) && presentation != 0
        };
        if !valid_presentation {
            return Err(value.error("invalid or duplicate presentation ID"));
        }
        if lane.status == ExecutionStatus::SuspendedAtBeat {
            let (loaded, id) = self.load_payload(
                &payload,
                step.expect("validated current step"),
                state.presentation_counter,
            )?;
            if loaded.presentation_id != presentation {
                return Err(payload.error("presentation ID does not match the playhead"));
            }
            state.capture_step_id(presentation, id);
            lane.payload = Some(loaded);
        } else if !payload.is_null() {
            return Err(payload.error("unexpected beat payload"));
        }
        if lane.status == ExecutionStatus::AwaitingChoice {
            lane.choice = Some(self.load_choice(
                script,
                &choice,
                step.expect("validated current step"),
                presentation,
            )?);
        } else if !choice.is_null() {
            return Err(choice.error("unexpected pending choice"));
        }
        if lane.status == ExecutionStatus::WaitingForClock {
            let step = step.expect("validated current step");
            let Some(clock) = pending_clock.filter(|_| pending_clock_step == Some(step)) else {
                return Err(value.error(format!("missing clock gate for playhead '{id}'")));
            };
            let anchor = self
                .clock_anchor(step)?
                .filter(|(clock_name, _)| match clock_name {
                    Some(name) => Some(*name) == state.clocks.active[&clock].name.as_deref(),
                    None => lane.default_clock == Some(clock),
                });
            let Some((_, position)) = anchor else {
                return Err(value.field("pendingClockStep")?.error(format!(
                    "the clock gate at line {} does not match the saved clock",
                    self.script[step].line_number
                )));
            };
            lane.clock_gate = Some(PendingClockGate {
                clock,
                step,
                position,
            });
        }
        for frame in value.field("calls")?.elements()? {
            lane.flow.calls.push(self.load_frame(script, &frame)?);
        }
        for entry in value.field("loops")?.elements()? {
            let target = entry.field("target")?;
            let step = script.require_step(&target, |_| true)?;
            let line = self.script[step].line_number;
            if self.loop_limit(step).is_none() {
                return Err(target.error(format!("the node at line {line} is no longer a loop")));
            }
            let limit = entry.field("limit")?.int(-1, i32::MAX)?;
            let iteration = entry.field("iteration")?.int(1, i32::MAX)?;
            if limit == 0 || (limit != -1 && iteration > limit) {
                return Err(entry.error("invalid loop limit or iteration"));
            }
            let resume = self.load_frame(script, &entry.field("resume")?)?;
            if !precedes(&self.script, resume.resume, step) {
                return Err(target.error(format!(
                    "the loop at line {line} does not precede its resume cursor"
                )));
            }
            let call_depth = entry
                .field("callDepth")?
                .int(0, lane.flow.calls.len() as i32)? as usize;
            lane.flow.loops.push(ActiveLoop {
                step,
                iteration,
                limit,
                resume,
                call_depth,
            });
        }
        Ok(lane)
    }

    fn load_track_wait(
        &self,
        script: &SnapshotScript<'_>,
        value: &SnapshotJson<'_>,
        state: &mut SnapshotState,
        track: Option<LaneId>,
    ) -> Result<(), RuntimeError> {
        let reference = value.field("pendingTrackStep")?;
        let step = script.require_step(&reference, |_| true)?;
        let next_tag = value.field("nextTag")?;
        let index = (next_tag.int(1, i32::MAX)? - 1) as usize;
        let node = &self.script[step];
        let line = node.line_number;
        let Some(&tag) = node.tags.get(index) else {
            return Err(next_tag.error(format!("no await tag at line {line}, tag index {index}")));
        };
        let track_lane = track.map(|id| &state.lanes[id.0]);
        let operation = TrackKind::from_name(&self.script[tag].name);
        let created = index.checked_sub(1).map(|i| node.tags[i]);
        let matches = match operation {
            Some(TrackKind::Await) => self
                .clock_tag_string(tag, "name")
                .is_some_and(|name| track_lane.is_none_or(|lane| lane.name.matches(name))),
            Some(TrackKind::AwaitCreated) => created.is_some_and(|tag| {
                TrackKind::from_name(&self.script[tag].name) == Some(TrackKind::Create)
                    && track_lane.is_none_or(|lane| {
                        lane.name
                            .matches(self.clock_tag_string(tag, "name").unwrap_or_default())
                    })
            }),
            _ => false,
        };
        if track == Some(ROOT) || Some(step) != state.lanes[0].flow.step || !matches {
            let id = track_lane.map_or("the already-ended track", |lane| lane.id.as_str());
            return Err(reference.error(format!(
                "the await tag at line {line}, tag index {index}, does not match '{id}'",
            )));
        }
        let main = &mut state.lanes[0];
        main.pending_track = track;
        main.pending_track_step = Some(step);
        main.pending_tag_index = index + 1;
        Ok(())
    }

    fn load_frame(
        &self,
        script: &SnapshotScript<'_>,
        value: &SnapshotJson<'_>,
    ) -> Result<CallFrame, RuntimeError> {
        let mut resume = script.resolve_cursor(&value.field("cursor")?)?;
        let frame_type = match value.field("type")?.string()? {
            "SectionCall" => CallFrameType::SectionCall,
            "InlineBranch" => CallFrameType::InlineBranch,
            "ConditionalBranch" => CallFrameType::ConditionalBranch,
            _ => return Err(value.error("unknown call frame type")),
        };
        let source_container = script.resolve_step(&value.field("container")?, |kind| {
            matches!(kind, StepKind::Container { .. })
        })?;
        let return_to_container = value.field("returnToContainer")?.bool()?;
        if (return_to_container || frame_type == CallFrameType::InlineBranch)
            && source_container.is_none()
        {
            return Err(value.error("missing source container for call frame"));
        }
        if let Some(container) =
            source_container.filter(|&step| !precedes(&self.script, resume, step))
        {
            return Err(value.error(format!(
                "the source container at line {} does not precede the return cursor",
                self.script[container].line_number
            )));
        }
        let loop_depth = value.field("loopDepth")?.int(0, i32::MAX)? as usize;
        resume.auto_policy = self.load_auto(&value.field("auto")?)?;
        Ok(CallFrame {
            resume,
            frame_type,
            loop_depth,
            source_container,
            return_to_container,
        })
    }

    fn load_auto(
        &self,
        value: &SnapshotJson<'_>,
    ) -> Result<Option<RuntimeAutoPolicy>, RuntimeError> {
        if value.is_null() {
            return Ok(None);
        }
        let file = value
            .find_field("filePath")?
            .map(|value| value.string())
            .transpose()?;
        let scope = optional_text(&value.field("scope")?)?
            .map(|label| {
                self.find_section(label.as_str(), file)
                    .filter(|_| !label.is_unpaired())
                    .ok_or_else(|| {
                        value.error(format!("AUTO scope section '{label}' was not found"))
                    })
            })
            .transpose()?;
        let use_estimated_reading_time = value.field("estimated")?.bool()?;
        let default_wait_seconds = value.field("seconds")?.double()?;
        let enabled = value.field("enabled")?.bool()?;
        Ok(Some(RuntimeAutoPolicy {
            scope,
            data: AutoPolicyData {
                enabled,
                use_estimated_reading_time,
                default_wait_seconds,
            },
        }))
    }

    fn load_payload(
        &self,
        value: &SnapshotJson<'_>,
        step: StepId,
        counter: i64,
    ) -> Result<(TextPayload, SavedText), RuntimeError> {
        let node = &self.script[step];
        let emits_beat = match &node.kind {
            StepKind::Text { .. } => true,
            StepKind::Directive { name } => {
                !eq_ci(name, "AUTO")
                    && !eq_ci(name, "AUTO_END")
                    && !self.immediate_control_directive(step)
            }
            _ => false,
        };
        if !emits_beat {
            return Err(value.error(format!(
                "the node at line {} does not emit a beat",
                node.line_number
            )));
        }
        let presentation = value.field("presentation")?.long(1, counter)?;
        let auto = self.load_auto(&value.field("auto")?)?.map(|auto| auto.data);
        let (mut payload, _) = self.build_beat_payload(step, presentation, auto);
        let id = SavedText::read(&value.field("stepId")?)?;
        payload.step_id = id.as_str().into();
        Ok((payload, id))
    }

    fn load_choice(
        &self,
        script: &SnapshotScript<'_>,
        choice: &SnapshotJson<'_>,
        step: StepId,
        presentation_id: i64,
    ) -> Result<ChoicePayload, RuntimeError> {
        let node = &self.script[step];
        let StepKind::Container { name, items, .. } = &node.kind else {
            return Err(choice.error("expected a choice container"));
        };
        let entries = choice.elements()?;
        if entries.len() > items.len() {
            return Err(choice.error(format!(
                "the choice at line {} is missing option {}",
                node.line_number,
                items.len()
            )));
        }
        let mut saved = Vec::with_capacity(entries.len());
        for value in &entries {
            let item = script.require_item(&value.field("item")?)?;
            saved.push((item, value));
        }
        if script.migration.is_some() {
            // The public choice indices and the next save must use the target order.
            saved.sort_by_key(|(item, _)| script.item_order(*item));
        }
        let mut options = Vec::with_capacity(entries.len());
        for ((item, value), &expected) in saved.into_iter().zip(items) {
            if item != expected {
                return Err(value.error("option does not belong to this choice position"));
            }
            let consumed = value.field("consumed")?.bool()?;
            let selectable = value.field("selectable")?.bool()?;
            options.push(self.build_choice_option(item, consumed, selectable).0);
        }
        let result = ChoicePayload {
            #[cfg(feature = "multi-file-projects")]
            file_path: self.script.step_file_path(step).map(str::to_owned),
            presentation_id,
            line_number: node.line_number,
            container_name: name.clone(),
            is_loop: self.loop_limit(step).is_some(),
            tags: node.tags.clone(),
            options,
        };
        if result.selectable_count() == 0 {
            return Err(choice.error("the pending choice has no selectable options"));
        }
        Ok(result)
    }

    fn load_retained(
        &self,
        script: &SnapshotScript<'_>,
        value: &SnapshotJson<'_>,
        state: &mut SnapshotState,
    ) -> Result<RetainedOutput, RuntimeError> {
        let id = load_lane_id(&value.field("lane")?, state.track_counter)?;
        let name = SavedText::read(&value.field("name")?)?;
        let step = script.require_step(&value.field("step")?, |kind| {
            matches!(kind, StepKind::Text { .. })
        })?;
        let payload_value = value.field("payload")?;
        let (mut payload, step_id) =
            self.load_payload(&payload_value, step, state.presentation_counter)?;
        let lane = if let Some(&lane) = state.lane_ids.get(id) {
            lane
        } else {
            if !name.is_empty()
                && !state
                    .named_tracks
                    .iter()
                    .any(|(key, lane)| key == &name && lane.is_none())
            {
                return Err(value.error(format!(
                    "retired playhead '{id}' has no terminal record for '{}'",
                    name.as_str()
                )));
            }
            let StepKind::Text { section, .. } = &self.script[step].kind else {
                unreachable!("retained outputs come from text steps");
            };
            let mut retired = Lane::new(section.unwrap_or(BlockId(0)), id.into(), name.clone());
            retired.flow.step = Some(step);
            retired.status = ExecutionStatus::Completed;
            let lane = LaneId(state.lanes.len());
            state.lanes.push(retired);
            lane
        };
        let playhead = &state.lanes[lane.0];
        if playhead.name != name {
            return Err(value.error(format!("playhead name does not match '{id}'")));
        }
        if let Some(active) = playhead
            .payload
            .as_ref()
            .filter(|active| active.presentation_id == payload.presentation_id)
        {
            let same_step_id = state
                .unpaired_step_ids
                .get(&active.presentation_id)
                .map_or_else(
                    || step_id.matches(&active.step_id),
                    |saved| saved == &step_id,
                );
            if playhead.flow.step != Some(step)
                || !same_step_id
                || state.released_main == payload.presentation_id
            {
                return Err(value.error("retained Main beat does not match its active payload"));
            }
            payload = active.clone();
        } else {
            if !state.presentation_ids.insert(payload.presentation_id) {
                return Err(value.error("duplicate retained presentation ID"));
            }
            state.capture_step_id(payload.presentation_id, step_id);
        }
        Ok(RetainedOutput {
            lane,
            step,
            presentation_id: payload.presentation_id,
            payload: Some(payload),
        })
    }

    fn load_clock(
        &self,
        script: &SnapshotScript<'_>,
        value: &SnapshotJson<'_>,
        state: &SnapshotState,
    ) -> Result<(ClockId, Clock), RuntimeError> {
        let reference = value.field("declaration")?;
        let step = script.require_step(&reference, |_| true)?;
        let tag_field = value.field("tag")?;
        let index = tag_field.int(0, i32::MAX)? as usize;
        let node = &self.script[step];
        let line = node.line_number;
        let Some(&tag) = node.tags.get(index) else {
            return Err(tag_field.error(format!(
                "no clock declaration at line {line}, tag index {index}"
            )));
        };
        let name = optional_text(&value.field("name")?)?;
        let source = optional_text(&value.field("source")?)?;
        if ClockKind::from_name(&self.script[tag].name) != Some(ClockKind::Declare)
            || !matches_optional(&name, self.clock_tag_string(tag, "name"))
            || !matches_optional(
                &source,
                self.clock_tag_string(tag, "source")
                    .filter(|source| !source.is_empty()),
            )
        {
            return Err(reference.error(format!(
                "the clock declaration at line {line}, tag index {index}, does not match the saved clock"
            )));
        }
        let id = ClockId(value.field("id")?.long(1, state.clocks.counter)?);
        let clock = Clock {
            name: name.map(SavedText::into_string),
            source_name: source.map(SavedText::into_string),
            owner_lane_id: load_lane_id(&value.field("owner")?, state.track_counter)?.into(),
            position: non_negative(&value.field("position")?)?,
            declared_at: non_negative(&value.field("declaredAt")?)?,
            line,
            declaration: step,
            declaration_tag_index: index,
        };
        if clock.declared_at > state.clocks.elapsed {
            return Err(value.error("invalid clock state"));
        }
        if value
            .find_field("override")?
            .map(|v| v.bool())
            .transpose()?
            == Some(true)
            || value
                .find_field("creationFailed")?
                .map(|v| v.bool())
                .transpose()?
                == Some(true)
            || value
                .find_field("overridePosition")?
                .map(|v| v.optional_double())
                .transpose()?
                .flatten()
                .is_some()
        {
            return Err(value.error("legacy host-created clocks require an explicit script source"));
        }
        Ok((id, clock))
    }

    fn install_snapshot(&mut self, state: SnapshotState) -> TurnResult {
        let mut deliveries: Vec<_> = state
            .retained
            .iter()
            .map(|output| (output.lane, output.payload.clone(), None))
            .collect();
        let main = &state.lanes[0];
        if state.has_separate_main_output() {
            deliveries.push((ROOT, main.payload.clone(), main.choice.clone()));
        }
        deliveries.sort_by_key(|(_, payload, choice)| {
            payload.as_ref().map_or_else(
                || {
                    choice
                        .as_ref()
                        .expect("restore delivery has content")
                        .presentation_id
                },
                |payload| payload.presentation_id,
            )
        });

        self.reset_execution_lanes();
        self.begin_session();
        self.lanes = state.lanes.into_iter().map(Some).collect();
        self.active_lanes = (0..state.active_count).map(LaneId).collect();
        self.named_tracks = state.named_tracks;
        self.clocks = state.clocks;
        self.restore_visited_items(state.visited);
        self.unpaired_step_ids = state.unpaired_step_ids;
        self.retained = state.retained.into_iter().map(Some).collect();
        self.rebind_retained_lanes();
        self.presentation_counter = state.presentation_counter;
        self.lane_counter = state.track_counter;
        self.conditions.evaluation_counter = state.evaluation_counter;
        self.ready_lanes = state.ready_lanes.into();
        self.pending_evaluation = state.pending_evaluation.map(|mut pending| {
            for request in &mut pending.requests {
                request.session_id.clone_from(&self.session_id);
            }
            pending
        });
        if state.released_main > 0 {
            self.released_main_output = Some(self.token_for(state.released_main));
        }
        // Re-use the saved sequence tail so re-delivery leaves a re-export unchanged.
        self.output_sequence = state.output_sequence - deliveries.len() as i64;
        self.revisions.bump_all();
        let mut turn = TurnResult {
            evaluation_requests: self.get_pending_evaluations().to_vec(),
            ..TurnResult::default()
        };
        for (lane, payload, choice) in deliveries {
            self.publish_output(
                StoryOutputKind::SnapshotRestored,
                lane,
                payload,
                choice,
                LanguageRefreshChange::Unchanged,
                &mut turn,
            );
        }
        turn
    }

    fn save_payload(&self, payload: Option<&TextPayload>) -> Json {
        payload.map_or(Json::Null, |payload| {
            let id = self
                .unpaired_step_ids
                .get(&payload.presentation_id)
                .map_or_else(|| payload.step_id.as_str().into(), SavedText::to_json);
            Json::object([
                ("presentation", payload.presentation_id.into()),
                ("stepId", id),
                (
                    "auto",
                    payload
                        .auto_policy
                        .map_or(Json::Null, |auto| save_auto(auto, None)),
                ),
            ])
        })
    }
}

#[derive(Default)]
struct SnapshotState {
    presentation_counter: i64,
    track_counter: i64,
    output_sequence: i64,
    released_main: i64,
    clocks: Clocks,
    lane_ids: HashMap<String, LaneId>,
    lanes: Vec<Lane>,
    active_count: usize,
    named_tracks: Vec<(SavedText, Option<LaneId>)>,
    visited: Vec<SavedText>,
    unpaired_step_ids: HashMap<i64, SavedText>,
    retained: Vec<RetainedOutput>,
    presentation_ids: HashSet<i64>,
    evaluation_counter: i64,
    pending_evaluation: Option<PendingEvaluation>,
    ready_lanes: Vec<LaneId>,
}

impl SnapshotState {
    fn has_separate_main_output(&self) -> bool {
        let main = &self.lanes[0];
        main.choice.is_some()
            || (main.payload.is_some() && !self.retained.iter().any(|output| output.lane == ROOT))
    }

    fn delivery_count(&self) -> i64 {
        self.retained.len() as i64 + i64::from(self.has_separate_main_output())
    }

    fn capture_step_id(&mut self, presentation: i64, id: SavedText) {
        if id.is_unpaired() {
            self.unpaired_step_ids.insert(presentation, id);
        }
    }

    fn find_lane(&self, value: &SnapshotJson<'_>) -> Result<LaneId, RuntimeError> {
        let id = value.string()?;
        self.lane_ids
            .get(id)
            .copied()
            .ok_or_else(|| value.error(format!("playhead '{id}' is not active")))
    }

    fn find_clock(&self, value: &SnapshotJson<'_>) -> Result<Option<ClockId>, RuntimeError> {
        if value.is_null() {
            return Ok(None);
        }
        let id = ClockId(value.long(1, self.clocks.counter)?);
        if self.clocks.active.contains_key(&id) {
            Ok(Some(id))
        } else {
            Err(value.error(format!("clock {} was not found", id.0)))
        }
    }
}

fn save_auto(auto: AutoPolicyData, scope: Option<&str>) -> Json {
    Json::object([
        ("enabled", auto.enabled.into()),
        ("estimated", auto.use_estimated_reading_time.into()),
        ("seconds", number(auto.default_wait_seconds)),
        ("scope", optional(scope)),
    ])
}

fn save_clock(
    script: &SnapshotScript<'_>,
    id: ClockId,
    clock: &Clock,
) -> Result<Json, RuntimeError> {
    Ok(Json::object([
        ("id", id.0.into()),
        ("name", optional(clock.name.as_deref())),
        ("source", optional(clock.source_name.as_deref())),
        ("owner", clock.owner_lane_id.as_str().into()),
        ("position", number(clock.position)),
        ("declaredAt", number(clock.declared_at)),
        (
            "declaration",
            script.reference(Some(Location::Step(clock.declaration)))?,
        ),
        ("tag", clock.declaration_tag_index.into()),
    ]))
}

fn can_snapshot(main: &Lane, has_retained: bool) -> bool {
    match main.status {
        ExecutionStatus::SuspendedAtBeat => main.payload.is_some(),
        ExecutionStatus::AwaitingChoice => main.choice.is_some(),
        ExecutionStatus::WaitingForClock => has_retained && main.clock_gate.is_some(),
        ExecutionStatus::WaitingForTrack => has_retained && main.pending_track_step.is_some(),
        _ => false,
    }
}

fn optional_text(value: &SnapshotJson<'_>) -> Result<Option<SavedText>, RuntimeError> {
    if value.is_null() {
        Ok(None)
    } else {
        SavedText::read(value).map(Some)
    }
}

fn matches_optional(saved: &Option<SavedText>, script: Option<&str>) -> bool {
    match (saved, script) {
        (Some(saved), Some(script)) => saved.matches(script),
        (None, None) => true,
        _ => false,
    }
}

fn non_negative(value: &SnapshotJson<'_>) -> Result<f64, RuntimeError> {
    let number = value.double()?;
    if number >= 0.0 {
        Ok(number)
    } else {
        Err(value.error("expected a non-negative number"))
    }
}

fn load_lane_id<'a>(value: &SnapshotJson<'a>, counter: i64) -> Result<&'a str, RuntimeError> {
    let id = value.string()?;
    let track = id.strip_prefix("track-").and_then(|index| {
        let index = index.trim_end_matches('\0');
        if index.bytes().all(|c| c.is_ascii_digit()) {
            index.parse::<i64>().ok()
        } else {
            None
        }
    });
    if id == "root" || track.is_some_and(|index| index > 0 && index <= counter) {
        Ok(id)
    } else {
        Err(value.error(format!("unknown playhead ID '{id}'")))
    }
}

fn precedes(script: &Script, cursor: ResumePosition, step: StepId) -> bool {
    cursor
        .index
        .checked_sub(1)
        .and_then(|i| cursor.steps.steps(script).get(i))
        == Some(&step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn export_records_every_reachable_option_with_the_visited_id() {
        let mut script =
            crate::parse("#choice\n  * [One]\n    : first\n  * [Two]\n    : second").unwrap();
        script.items[0].id = "SELECTED".into();
        script.items[1].id = "selected".into();
        let mut session = Sequencer::new(script);
        session.start(None, None, None).unwrap();
        session.visit_item("Selected".into());
        session.visit_item("unmapped".into());
        let snapshot = Json::parse(&session.export_snapshot().unwrap()).unwrap();
        let visited = snapshot.get("visited").unwrap().as_array().unwrap();
        let paths: Vec<_> = visited
            .iter()
            .map(|item| item.get("path").and_then(Json::as_str).unwrap())
            .collect();
        assert_eq!(paths, ["/0/0", "/0/1"]);
        assert_eq!(
            snapshot.get("otherVisitedIds").unwrap().as_array().unwrap(),
            &[Json::from("unmapped")]
        );
    }

    #[test]
    fn fingerprint_also_detects_programmatic_edits_to_the_effective_script() {
        let mut script = crate::parse(": original").unwrap();
        let mut original = Sequencer::new(script.clone());
        original.start(None, None, None).unwrap();
        let snapshot = original.export_snapshot().unwrap();
        let StepKind::Text { text_variants, .. } = &mut script.steps[0].kind else {
            unreachable!()
        };
        text_variants[0].1 = "edited".into();

        let mut edited = Sequencer::new(script);
        let restored = edited.restore_snapshot(&snapshot).unwrap();
        assert!(restored.script_changed);
        assert_ne!(edited.export_snapshot().unwrap(), snapshot);
    }

    #[test]
    fn restored_counters_wrap_like_signed_csharp_counters() {
        let mut session = Sequencer::new(crate::parse(": first\n: second\n: third").unwrap());
        session.start(None, None, None).unwrap();
        let mut snapshot = session.export_snapshot().unwrap();
        for field in ["presentationCounter", "outputSequence"] {
            snapshot = snapshot.replace(
                &format!("\"{field}\":1"),
                &format!("\"{field}\":{}", i64::MAX - 1),
            );
        }
        session.restore_snapshot(&snapshot).unwrap();
        for counter in [i64::MAX, i64::MIN] {
            let turn = session.step(None).unwrap();
            assert_eq!(turn.outputs[0].sequence, counter);
            assert_eq!(session.current_presentation_id(), counter);
        }
    }

    #[test]
    fn escaped_unpaired_utf16_survives_restore_and_export() {
        let script =
            crate::parse("#.track(source=Aux, name=bell)\n: Main\n=== Aux ===\n  : Auxiliary")
                .unwrap();
        let mut session = Sequencer::new(script);
        session.start(None, None, None).unwrap();
        let step_id = &session.current_payload().unwrap().step_id;
        let snapshot = session
            .export_snapshot()
            .unwrap()
            .replace(step_id, r"\ud801")
            .replace(r#""bell""#, r#""\ud800""#)
            .replace(
                r#""sourcePositions":[]"#,
                r#""sourcePositions":[{"source":"\ud802","position":-1},{"source":"�","position":2}]"#,
            )
            .replace(
                r#""otherVisitedIds":[]"#,
                r#""otherVisitedIds":["\ud804","�"]"#,
            );

        let restored = session.restore_snapshot(&snapshot).unwrap();
        assert!(!restored.script_changed);
        assert!(restored.turn.outputs.iter().any(|output| {
            output.is_main
                && output
                    .payload
                    .as_ref()
                    .is_some_and(|payload| payload.step_id == "�")
        }));
        assert_eq!(session.export_snapshot().unwrap(), snapshot);
    }
}
