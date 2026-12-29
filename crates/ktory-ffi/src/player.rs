use crate::projection;
use ktory_bridge as bridge;
use ktory_core::{json::Json, runtime::*};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum TickPhase {
    All,
    Displays,
    Session,
}

pub struct Player {
    initial_namespace: Option<u32>,
    changes: Option<bridge::StateChanges>,
    seq: Sequencer,
    stage: Option<bridge::stage::StageStateReducer>,
    policy: MultiTrackPresentationController,
    // A track may end before its last visible statement expires.
    lifetimes: BTreeMap<String, DisplayLifetimeController>,
}

fn string<'a>(j: &'a Json, field: &str) -> Result<&'a str, String> {
    j.get(field)
        .and_then(Json::as_str)
        .ok_or_else(|| format!("Expected string {field}"))
}
fn optional<'a>(j: &'a Json, field: &str) -> Result<Option<&'a str>, String> {
    match j.get(field) {
        Some(Json::Null) | None => Ok(None),
        _ => string(j, field).map(Some),
    }
}
fn integer<T: std::str::FromStr>(j: &Json, field: &str) -> Result<T, String> {
    if let Some(Json::Number(n)) = j.get(field) {
        if let Ok(v) = n.parse() {
            return Ok(v);
        }
    }
    Err(format!("Expected integer {field}"))
}
fn boolean(j: &Json, field: &str) -> Result<bool, String> {
    if let Some(Json::Bool(v)) = j.get(field) {
        return Ok(*v);
    }
    Err(format!("Expected boolean {field}"))
}
fn token(j: &Json) -> Result<PresentationToken, String> {
    Ok(PresentationToken {
        session_id: optional(j, "sessionId")?.map(String::from),
        presentation_id: integer(j, "presentationId")?,
    })
}
pub fn samples(j: &Json) -> Result<Vec<(String, Option<f64>)>, String> {
    let Json::Object(fields) = j else {
        return Err("Expected source position object".into());
    };
    fields
        .iter()
        .map(|(k, v)| {
            let position = match v {
                Json::Null => None,
                Json::Number(v) => Some(v.parse::<f64>().map_err(|e| e.to_string())?),
                _ => return Err("Expected numeric or null clock position".into()),
            };
            Ok((k.clone(), position))
        })
        .collect()
}

#[derive(Default)]
struct Batch {
    events: Vec<Json>,
    failure: Option<Json>,
    resume_timing: bool,
}
impl Batch {
    fn event(&mut self, kind: &str, value: Json) {
        self.events
            .push(Json::object([("kind", kind.into()), ("value", value)]));
    }
    fn fail(&mut self, e: RuntimeError, failed_turn: Option<Json>) {
        self.failure = Some(Json::object([
            ("kind", format!("{:?}", e.kind).into()),
            ("message", e.message.into()),
            ("turn", failed_turn.unwrap_or(Json::Null)),
        ]));
    }
}

impl Player {
    pub fn new(source: &str, namespace: u32) -> Result<Self, String> {
        let script = PreparedScript::parse(source).map_err(crate::syntax_error)?;
        Ok(Self::with_sequencer(
            script.into_sequencer(namespace.into()),
            namespace,
        ))
    }

    pub fn from_project(request: &Json, namespace: u32) -> Result<Self, String> {
        let bundle = ktory_core::ProjectBundle::from_json(
            request.get("files").ok_or("Expected project files.")?,
        )?;
        let script = bundle
            .compile(
                request.get("entryPath").and_then(Json::as_str),
                request.get("entryBlock").and_then(Json::as_str),
            )
            .map_err(crate::syntax_error)?;
        Ok(Self::with_sequencer(
            Sequencer::with_session_namespace(script, namespace.into()),
            namespace,
        ))
    }

    fn with_sequencer(seq: Sequencer, namespace: u32) -> Self {
        let mut policy = MultiTrackPresentationController::default();
        policy.max_advances_per_batch = 1;
        Self {
            initial_namespace: Some(namespace),
            changes: None,
            stage: None,
            seq,
            policy,
            lifetimes: BTreeMap::new(),
        }
    }
    pub fn debug(&self) -> Result<Json, String> {
        projection::debug(&self.seq, &self.policy)
    }
    fn record_turn(&mut self, b: &mut Batch, t: TurnResult) -> Result<(), String> {
        for o in &t.outputs {
            if matches!(
                o.kind,
                StoryOutputKind::Content | StoryOutputKind::SnapshotRestored
            ) {
                self.lifetimes.remove(&o.track_id);
                if let Some(payload) = &o.payload {
                    let mut life = DisplayLifetimeController::default();
                    life.show(self.seq.script(), payload, &o.token);
                    if life.duration_seconds().is_some()
                        && payload.step_type == StepType::Text
                        && payload.has_display_text()
                    {
                        self.lifetimes.insert(o.track_id.clone(), life);
                    }
                }
            }
        }
        if !t.deliveries.is_empty() || !t.evaluation_requests.is_empty() {
            let mut turn = projection::turn(&self.seq, &t)?;
            if let Some(stage) = &mut self.stage {
                if let Json::Object(fields) = &mut turn {
                    let frames =
                        stage
                            .frames(self.seq.script(), &t)
                            .into_iter()
                            .map(|(index, frame)| {
                                Json::object([
                                    ("index", Json::number(index)),
                                    ("frame", frame.stringify().into()),
                                ])
                            });
                    fields.push(("stage".into(), Json::Array(frames.collect())));
                }
            }
            b.event("turn", turn);
        }
        Ok(())
    }
    fn turn(&mut self, b: &mut Batch, op: OperationResult) -> Result<(), String> {
        match op {
            Ok(t) => self.record_turn(b, t),
            Err(e) => {
                b.fail(e.error, Some(projection::turn(&self.seq, &e.turn)?));
                Ok(())
            }
        }
    }
    fn policy_result(&mut self, b: &mut Batch, result: PresentationResult) -> Result<(), String> {
        for delivery in result.deliveries {
            match delivery.kind {
                PresentationDeliveryKind::TurnCompleted(t) => self.record_turn(b, *t)?,
                PresentationDeliveryKind::FastForwardRequested(_) => {
                    b.event("reveal", bridge::token(&delivery.token))
                }
                PresentationDeliveryKind::HideRequested => {
                    b.event("hide", bridge::token(&delivery.token))
                }
                _ => {}
            }
        }
        Ok(())
    }
    fn policy_op(
        &mut self,
        b: &mut Batch,
        result: PresentationOperationResult,
    ) -> Result<(), String> {
        match result {
            Ok(p) => self.policy_result(b, p),
            Err(e) => {
                if let Some(p) = e.presentation {
                    self.policy_result(b, p)?;
                }
                let turn = e
                    .turn
                    .as_ref()
                    .map(|t| projection::turn(&self.seq, t))
                    .transpose()?;
                b.fail(e.error, turn);
                Ok(())
            }
        }
    }
    fn ready(&self) -> bool {
        self.policy.get_controller("root").is_some_and(|p| {
            p.phase() == PresentationPhase::Holding
                && !p.auto_advance_on_hold_end()
                && p.can_handle_user_click(&self.seq)
        })
    }
    fn reply(&mut self, b: Batch) -> Result<Json, String> {
        let state = if let Some(changes) = &mut self.changes {
            let reset = changes.needs_reset(&self.seq, Some(changes.revision()));
            changes.project(&mut self.seq, reset, false)?
        } else {
            projection::state(&self.seq)?
        };
        Ok(Json::object([
            ("events", Json::Array(b.events)),
            ("error", b.failure.unwrap_or(Json::Null)),
            ("state", state),
            ("deferred", self.policy.has_deferred_advance().into()),
            ("resumeTiming", b.resume_timing.into()),
            ("ready", self.ready().into()),
        ]))
    }
    pub fn invoke(&mut self, j: &Json) -> Result<Json, String> {
        let method = string(j, "method")?;
        let initial_namespace = self.initial_namespace.take();
        if method == "initializeAst" {
            let namespace = initial_namespace.ok_or("AST initialization requires a new handle")?;
            let script = crate::managed_script::decode(j.get("script").ok_or("Missing script")?)?;
            self.seq = Sequencer::with_session_namespace(script, namespace.into());
            return projection::state(&self.seq);
        }
        let mut batch = Batch::default();
        let s = &mut self.seq;
        let op = match method {
            "observe" => {
                return self
                    .changes
                    .get_or_insert_with(Default::default)
                    .project(s, true, false);
            }
            "stageSnapshot" => {
                return Ok(self
                    .stage
                    .as_ref()
                    .ok_or("Stage is disabled")?
                    .snapshot()
                    .into())
            }
            "enableStage" => {
                self.stage = Some(match optional(j, "state")? {
                    Some(state) => bridge::stage::StageStateReducer::restore(state)?,
                    None => bridge::stage::StageStateReducer::default(),
                });
                self.policy.directive_timing =
                    (!boolean(j, "reduceMotion")?).then_some(bridge::stage::timing);
                return Ok(Json::Null);
            }
            "configure" => {
                s.condition_mode = match integer(j, "conditionMode")? {
                    0 => UnknownConditionMode::AskHost,
                    1 => UnknownConditionMode::TreatUnknownAsTrue,
                    2 => UnknownConditionMode::TreatUnknownAsFalse,
                    _ => return Err("Invalid condition mode".into()),
                };
                s.max_instruction_budget_per_advance = integer(j, "advanceBudget")?;
                s.max_instruction_budget_per_batch = integer(j, "batchBudget")?;
                s.max_active_lanes = integer(j, "maxLanes")?;
                if j.get("stateDeltas") == Some(&Json::Bool(true)) {
                    self.changes.get_or_insert_with(Default::default);
                }
                return Ok(Json::Null);
            }
            "start" => {
                self.lifetimes.clear();
                s.start(
                    optional(j, "entry")?,
                    optional(j, "primary")?,
                    optional(j, "secondary")?,
                )
            }
            "step" => s.step_with_token(&token(j)?),
            "choice" => s.submit_choice_with_token(string(j, "id")?, &token(j)?),
            "break" => s.break_loop_with_token(&token(j)?),
            "invalidate" => {
                self.lifetimes.clear();
                s.invalidate_session()
            }
            "languages" => {
                if j.get("sessionId").is_some() {
                    s.set_language_output_with_token(
                        optional(j, "primary")?,
                        optional(j, "secondary")?,
                        &token(j)?,
                    )
                } else {
                    s.set_language_output(optional(j, "primary")?, optional(j, "secondary")?)
                }
            }
            "secondary" => {
                if j.get("sessionId").is_some() {
                    s.set_secondary_language_with_token(optional(j, "secondary")?, &token(j)?)
                } else {
                    s.set_secondary_language(optional(j, "secondary")?)
                }
            }
            "section" if j.get("sessionId").is_none() => s.set_section_language_output(
                string(j, "section")?,
                string(j, "primary")?,
                optional(j, "secondary")?,
            ),
            "clearSection" if j.get("sessionId").is_none() => {
                s.clear_section_language_output(string(j, "section")?)
            }
            "section" => s.set_section_language_output_with_token(
                string(j, "section")?,
                string(j, "primary")?,
                optional(j, "secondary")?,
                &token(j)?,
            ),
            "clearSection" => {
                s.clear_section_language_output_with_token(string(j, "section")?, &token(j)?)
            }
            "variable" => s.set_variable(string(j, "name")?, boolean(j, "value")?),
            "evaluate" if j.get("answers") == Some(&Json::Null) => {
                s.provide_evaluations(string(j, "sessionId")?, None)
            }
            "evaluate" => {
                let Some(Json::Object(fields)) = j.get("answers") else {
                    return Err("Expected answers".into());
                };
                let answers = fields
                    .iter()
                    .map(|(id, v)| {
                        let Json::Bool(answer) = v else {
                            return Err("Expected boolean evaluation".to_owned());
                        };
                        Ok((id.parse::<i64>().map_err(|e| e.to_string())?, *answer))
                    })
                    .collect::<Result<Vec<_>, _>>()?;
                s.provide_evaluations(string(j, "sessionId")?, Some(&answers))
            }
            "release" => {
                let t = token(j)?;
                if t.session_id() == s.current_session_id() {
                    self.lifetimes.retain(|_, life| life.token() != &t);
                }
                s.release_output(&t)
            }
            "context" => return s.main_execution_context().map_err(|e| e.message),
            "snapshot" => return s.export_snapshot().map(Json::from).map_err(|e| e.message),
            "scriptFingerprint" => return Ok(s.script_fingerprint().into()),
            "releaseBaseline" => return Ok(s.export_release_baseline().into()),
            "buildMigration" => {
                return s
                    .build_snapshot_migration(string(j, "baseline")?)
                    .map(Json::from)
                    .map_err(|e| e.message)
            }
            "restore" | "restoreRelease" => {
                let saved = string(j, "snapshot")?;
                let result = if method == "restoreRelease" {
                    s.restore_release_snapshot(saved, optional(j, "migration")?)
                } else {
                    s.restore_snapshot(saved)
                };
                match result {
                    Ok(r) => {
                        self.lifetimes.clear();
                        batch.event("restored", r.script_changed.into());
                        self.record_turn(&mut batch, r.turn)?
                    }
                    Err(e) => batch.fail(e, None),
                }
                return self.reply(batch);
            }
            "clocks" => {
                let positions = samples(j.get("sources").ok_or("Missing sources")?)?;
                s.update_clocks(
                    number(j, "delta")?,
                    Some(&positions),
                    string(j, "sessionId")?,
                )
            }
            "sync" | "prepare" | "advance" | "printed" | "timing" | "refresh" => {
                let p = match method {
                    "sync" => self.policy.synchronize(s),
                    "prepare" => self.policy.prepare_current_presentation(s),
                    "advance" => self.policy.handle_user_click(s, &token(j)?),
                    "printed" => self.policy.notify_printing_finished(s, &token(j)?),
                    "timing" => self
                        .policy
                        .update_presentation(s, number(j, "delta")?, &token(j)?),
                    _ => Ok(self.policy.refresh_language(s, false, true)),
                };
                self.policy_op(&mut batch, p)?;
                return self.reply(batch);
            }
            "displayFinished" => {
                let t = token(j)?;
                if let Some(life) = self.lifetimes.values_mut().find(|life| life.token() == &t) {
                    let p = life.notify_printing_finished(&t);
                    self.policy_result(&mut batch, p)?;
                }
                return self.reply(batch);
            }
            _ => return Err(format!("Unknown player method {method}")),
        };
        self.turn(&mut batch, op)?;
        self.reply(batch)
    }
    pub fn tick(
        &mut self,
        delta: f64,
        positions: &[(String, Option<f64>)],
        phase: TickPhase,
    ) -> Result<Option<Json>, String> {
        if !delta.is_finite() || delta < 0.0 {
            return Err("Expected finite nonnegative delta".into());
        }
        if phase != TickPhase::Displays
            && positions.is_empty()
            && self.lifetimes.is_empty()
            && self.policy.try_tick_idle_main(&mut self.seq, delta)
        {
            return Ok(None);
        }
        let mut b = Batch::default();
        let ready = self.ready();
        if phase != TickPhase::Session {
            for life in self.lifetimes.values_mut() {
                if life.is_counting() {
                    let result = life.update(delta).map_err(|e| e.to_string())?;
                    for d in result.deliveries {
                        b.event("hide", bridge::token(&d.token));
                    }
                }
            }
        }
        if phase != TickPhase::Displays
            && !matches!(
                self.seq.status(),
                ExecutionStatus::Completed | ExecutionStatus::Error
            )
            && !self.seq.current_session_id().is_empty()
        {
            let old = self.seq.current_presentation_token();
            let op = self
                .seq
                .update_clocks(delta, Some(positions), old.session_id());
            self.turn(&mut b, op)?;
            if b.events.is_empty() && b.failure.is_none() {
                if self.policy.has_deferred_advance() {
                    let p = self.policy.synchronize(&mut self.seq);
                    self.policy_op(&mut b, p)?;
                }
                if b.events.is_empty()
                    && b.failure.is_none()
                    && self
                        .policy
                        .get_controller("root")
                        .is_some_and(|p| p.current_presentation_token() == &old)
                {
                    let p = self.policy.update_presentation(&mut self.seq, delta, &old);
                    self.policy_op(&mut b, p)?;
                } else if !b.events.is_empty() {
                    b.resume_timing = true;
                }
            } else {
                b.resume_timing = true;
            }
        }
        if b.events.is_empty() && b.failure.is_none() && ready == self.ready() {
            Ok(None)
        } else {
            self.reply(b).map(Some)
        }
    }
}
fn number(j: &Json, key: &str) -> Result<f64, String> {
    match j.get(key) {
        Some(Json::Number(v)) => v.parse::<f64>().map_err(|e| e.to_string()),
        _ => Err(format!("Expected numeric {key}")),
    }
}
