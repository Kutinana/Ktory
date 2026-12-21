mod presentation;

use ktory_bridge::{self as state, array, optional, StateJson};
use ktory_core::{
    ast::TagId,
    json::Json,
    runtime::{
        ClockResetRequest, ExecutionStatus, ExecutionTrace, LaneTagDispatch,
        MultiTrackPresentationController, OperationResult, PreparedScript, PresentationToken,
        Sequencer, StoryOutput, StoryOutputKind, TraceKind, TurnDeliveryKind, TurnResult,
        UnknownConditionMode,
    },
    Script,
};
use presentation::Displays;

// Index into the current reply, never into the bounded diagnostic histories.
enum Delivery {
    Content(usize, Vec<TagId>, bool),
    Tags(u32, bool, Vec<TagId>),
    ClockReset(usize),
}

impl Delivery {
    fn project(&self, shape: &StateJson<'_>) -> Json {
        match self {
            Self::Content(index, tags, partial) => {
                let key = if *partial {
                    "contextIndex"
                } else {
                    "outputIndex"
                };
                Json::object([(key, (*index).into()), ("tags", shape.tags(tags))])
            }
            Self::Tags(line, main, tags) => Json::object([
                ("lineNumber", (*line).into()),
                ("isMain", (*main).into()),
                ("tags", shape.tags(tags)),
            ]),
            Self::ClockReset(index) => Json::object([("clockResetIndex", (*index).into())]),
        }
    }
}

#[derive(Default)]
struct Deliveries {
    events: Vec<Delivery>,
    lane_tags: Vec<LaneTagDispatch>,
    diagnostics: Vec<ExecutionTrace>,
    outputs: Vec<StoryOutput>,
    clock_resets: Vec<ClockResetRequest>,
    appended: [usize; 2],
    displays: Displays,
}

impl Deliveries {
    fn consume(&mut self, turn: TurnResult, script: &Script) {
        self.displays.consume_outputs(script, &turn.outputs);
        let first = self.events.len();
        for (i, d, groups) in state::delivery_groups_rev(&turn) {
            self.events.push(match d.kind {
                TurnDeliveryKind::Output
                    if turn.outputs[d.index].kind == StoryOutputKind::Content =>
                {
                    Delivery::Content(
                        self.outputs.len() + d.index,
                        groups
                            .iter()
                            .flat_map(|group| group.tags.iter().copied())
                            .collect(),
                        turn.deliveries[i].kind != TurnDeliveryKind::Output,
                    )
                }
                TurnDeliveryKind::LaneTags => {
                    let group = &turn.lane_tag_dispatches[d.index];
                    Delivery::Tags(group.line_number, group.is_main, group.tags.clone())
                }
                TurnDeliveryKind::ClockReset => {
                    Delivery::ClockReset(self.clock_resets.len() + d.index)
                }
                _ => continue,
            });
        }
        self.events[first..].reverse();
        let before = [self.lane_tags.len(), self.diagnostics.len()];
        self.outputs.extend(turn.outputs);
        self.clock_resets.extend(turn.clock_reset_requests);
        self.lane_tags.extend(turn.lane_tag_dispatches);
        self.diagnostics.extend(
            turn.diagnostics
                .into_iter()
                .filter(|trace| matches!(trace.kind, TraceKind::Warning | TraceKind::InputIgnored)),
        );
        for (i, after) in [self.lane_tags.len(), self.diagnostics.len()]
            .into_iter()
            .enumerate()
        {
            self.appended[i] = (self.appended[i] + (after - before[i])).min(50);
        }
        keep_recent(&mut self.lane_tags);
        keep_recent(&mut self.diagnostics);
    }

    fn consume_result(&mut self, result: OperationResult, script: &Script) -> Result<(), String> {
        match result {
            Ok(turn) => {
                self.consume(turn, script);
                Ok(())
            }
            Err(error) => {
                self.consume(error.turn, script);
                Err(error.error.message)
            }
        }
    }
}

fn keep_recent<T>(entries: &mut Vec<T>) {
    const LIMIT: usize = 50;
    entries.drain(..entries.len().saturating_sub(LIMIT));
}

#[derive(Default)]
pub(super) struct Session {
    sequencer: Option<Sequencer>,
    policy: MultiTrackPresentationController,
    deliveries: Deliveries,
    generation: u32,
    cursor: Option<u32>,
    changes: state::StateChanges,
}

impl Session {
    #[cfg(feature = "incremental-lint")]
    pub(super) fn refresh_source(&mut self, source: &str, cursor: u32) -> Result<Json, String> {
        let Some(seq) = self.sequencer.as_mut() else {
            return Ok(Json::Null);
        };
        let script = ktory_core::parse(source).map_err(|error| error.full_message())?;
        let Some(turn) = seq.refresh_dialogue(script) else {
            return Ok(Json::Null);
        };
        self.cursor = Some(cursor);
        self.deliveries.consume(turn, seq.script());
        let refresh = self.policy.refresh_language(seq, false, true);
        self.deliveries.consume_policy(Ok(refresh), seq.script())?;
        self.serialize_state(None, None)
    }
    pub(super) fn invoke(&mut self, handle: u32, request: &str) -> Result<Json, String> {
        let request = Json::parse(request).map_err(|error| error.to_string())?;
        self.cursor = match request.get("cursor") {
            Some(Json::Number(v)) => Some(v.parse().map_err(|_| "Invalid state cursor.")?),
            _ => None,
        };
        let method = request
            .get("method")
            .and_then(Json::as_str)
            .ok_or("Session request requires a method.")?;
        let args = Args(
            request
                .get("args")
                .and_then(Json::as_array)
                .ok_or("Session request requires an argument array.")?,
        );
        let method = Method::parse(method)?;
        if method == Method::Start {
            return self.start(
                handle,
                args.optional_string(0)?,
                &Args(args.0.get(1..).unwrap_or_default()),
            );
        }
        if method == Method::ReportClockPosition && args.get(3).is_some() && args.get(0).is_none() {
            return Err("Value cannot be null. (Parameter 'key')".into());
        }

        let Some(sequencer) = self.sequencer.as_mut() else {
            return match method {
                Method::ProvideEvaluations => Err("No active session.".into()),
                #[cfg(feature = "snapshots")]
                Method::ExportSnapshot | Method::RestoreSnapshot => {
                    Err("No active session.".into())
                }
                _ => Ok(Json::object([])),
            };
        };

        let previous = (sequencer.current_presentation_id(), sequencer.status());
        match method {
            Method::Observe => {
                self.cursor = Some(0);
            }
            Method::ReleaseOutput => {
                let token = args.token(0)?;
                self.deliveries.displays.release(&token);
                self.deliveries
                    .consume_result(sequencer.release_output(&token), sequencer.script())?;
            }
            #[cfg(feature = "snapshots")]
            Method::ExportSnapshot => {
                let snapshot = sequencer.export_snapshot().map_err(|error| error.message)?;
                return self.serialize_state(Some(snapshot), None);
            }
            #[cfg(feature = "snapshots")]
            Method::RestoreSnapshot => {
                let result = sequencer
                    .restore_snapshot(args.optional_string(0)?.unwrap_or_default())
                    .map_err(|error| error.message)?;
                self.deliveries.displays = Displays::default();
                self.deliveries.consume(result.turn, sequencer.script());
                self.deliveries.prepare(&mut self.policy, sequencer)?;
                return self.serialize_state(None, Some(result.script_changed));
            }
            Method::Printed | Method::Click | Method::RequestAdvance => {
                let token = args.token(0)?;
                let result = match method {
                    Method::Printed => {
                        self.deliveries.displays.finish_printing(&token);
                        if self
                            .policy
                            .get_controller("root")
                            .is_some_and(|main| main.current_presentation_token() == &token)
                        {
                            self.policy.notify_printing_finished(sequencer, &token)
                        } else {
                            Ok(Default::default())
                        }
                    }
                    Method::Click => self.policy.handle_user_click(sequencer, &token),
                    _ => self.policy.request_advance(sequencer, &token),
                };
                self.deliveries.consume_policy(result, sequencer.script())?;
                return self.serialize_state(None, None);
            }
            Method::Tick => {
                let delta = args.number(0)?;
                let session_id = args.optional_string(1)?.unwrap_or_default();
                let sources = args.sources(2)?;
                self.deliveries.tick(
                    &mut self.policy,
                    sequencer,
                    delta,
                    session_id,
                    sources.as_deref(),
                )?;
                return self.serialize_state(None, None);
            }
            Method::Step | Method::Choice | Method::Break => {
                let first = usize::from(method == Method::Choice);
                let token = args.token(first)?;
                if let Some(delta) = args.optional_number(first + 2)? {
                    if sequencer.matches_current_presentation(&token) {
                        let sources = args.sources(first + 3)?;
                        self.deliveries.consume_result(
                            sequencer.update_clocks(delta, sources.as_deref(), token.session_id()),
                            sequencer.script(),
                        )?;
                    }
                }
                let result = match method {
                    Method::Step => sequencer.step_with_token(&token),
                    Method::Choice => sequencer.submit_choice_with_token(args.string(0)?, &token),
                    _ => sequencer.break_loop_with_token(&token),
                };
                self.deliveries.consume_result(result, sequencer.script())?;
            }
            Method::SetLanguage | Method::SetSecondaryLanguage => {
                let locale = args.optional_string(0)?;
                let token = args.token(1)?;
                let result = if method == Method::SetLanguage {
                    sequencer.set_language_with_token(locale, &token)
                } else {
                    sequencer.set_secondary_language_with_token(locale, &token)
                };
                self.deliveries.consume_result(result, sequencer.script())?;
                let refresh = self.policy.refresh_language(
                    sequencer,
                    method == Method::SetSecondaryLanguage,
                    true,
                );
                self.deliveries
                    .consume_policy(Ok(refresh), sequencer.script())?;
            }
            Method::ReportClockPosition => {
                let source = args.optional_string(0)?.unwrap_or_default();
                let position = args.number(1)?;
                let session_id = args.optional_string(2)?.unwrap_or_default();
                let result = if let Some(delta) = args.optional_number(3)? {
                    let mut sources = args.sources(4)?.unwrap_or_default();
                    if let Some((_, previous)) = sources.iter_mut().find(|(key, _)| key == source) {
                        *previous = Some(position);
                    } else {
                        sources.push((source.into(), Some(position)));
                    }
                    sequencer.update_clocks(delta, Some(&sources), session_id)
                } else {
                    sequencer.publish_clock_position(source, position, session_id)
                };
                self.deliveries.consume_result(result, sequencer.script())?;
            }
            Method::AdvanceClocks => {
                let delta = args.number(0)?;
                let session_id = args.optional_string(1)?.unwrap_or_default();
                let sources = args.sources(2)?;
                if args.0.get(2) == Some(&Json::Null)
                    && session_id == sequencer.current_session_id()
                    && !matches!(
                        sequencer.status(),
                        ExecutionStatus::Error | ExecutionStatus::Completed
                    )
                {
                    return Err("Value cannot be null. (Parameter 'sourcePositions')".into());
                }
                self.deliveries.consume_result(
                    sequencer.update_clocks(delta, sources.as_deref(), session_id),
                    sequencer.script(),
                )?;
            }
            Method::ProvideEvaluations => {
                let session_id = args.optional_string(0)?.unwrap_or_default();
                let answers = args.answers(1)?;
                self.deliveries.consume_result(
                    sequencer.provide_evaluations(session_id, answers.as_deref()),
                    sequencer.script(),
                )?;
            }
            Method::Start => unreachable!("start handled separately"),
        }
        if previous != (sequencer.current_presentation_id(), sequencer.status()) {
            self.deliveries.prepare(&mut self.policy, sequencer)?;
        }
        self.serialize_state(None, None)
    }

    pub(super) fn start_source(
        &mut self,
        handle: u32,
        source: &str,
        options: &str,
    ) -> Result<Json, String> {
        let options = Json::parse(options).map_err(|error| error.to_string())?;
        self.cursor = Some(0);
        self.start(
            handle,
            Some(source),
            &Args(options.as_array().ok_or("Expected startup options.")?),
        )
    }

    fn start(
        &mut self,
        handle: u32,
        script: Option<&str>,
        args: &Args<'_>,
    ) -> Result<Json, String> {
        // A failed reload discards the previous story and all buffered deliveries.
        let options = StartOptions::parse(args)?;
        self.reset_for_start();
        let script = script.ok_or("Object reference not set to an instance of an object.")?;
        let script = PreparedScript::parse(script).map_err(|error| error.full_message())?;
        let namespace = self.next_namespace(handle)?;
        self.start_sequencer(script.into_sequencer(namespace), options)
    }

    #[cfg(feature = "multi-file-projects")]
    pub(super) fn start_project(&mut self, handle: u32, request: &str) -> Result<Json, String> {
        let request = Json::parse(request).map_err(|error| error.to_string())?;
        let options = StartOptions::parse(&Args(
            request
                .get("options")
                .and_then(Json::as_array)
                .ok_or("Expected project startup options.")?,
        ))?;
        let entry_path = request.get("entryPath").and_then(Json::as_str);
        self.cursor = Some(0);
        self.reset_for_start();
        let bundle = ktory_core::ProjectBundle::from_json(
            request.get("files").ok_or("Expected project files.")?,
        )?;
        let script = bundle.compile(entry_path, options.entry).map_err(|error| {
            match error.params.path.as_deref() {
                Some(path) => format!("{path}: {}", error.full_message()),
                None => error.full_message(),
            }
        })?;
        let namespace = self.next_namespace(handle)?;
        self.start_sequencer(
            Sequencer::with_session_namespace(script, namespace),
            StartOptions {
                entry: None,
                ..options
            },
        )
    }

    fn reset_for_start(&mut self) {
        self.sequencer = None;
        self.policy = MultiTrackPresentationController::default();
        // Yield new story outputs before another automatic advance can consume them.
        self.policy.max_advances_per_batch = 1;
        self.deliveries = Deliveries::default();
        self.changes = state::StateChanges::default();
    }

    fn next_namespace(&mut self, handle: u32) -> Result<u64, String> {
        self.generation = self
            .generation
            .checked_add(1)
            .ok_or("Session generation limit reached.")?;
        Ok((u64::from(handle) << 32) | u64::from(self.generation))
    }

    fn start_sequencer(
        &mut self,
        mut sequencer: Sequencer,
        options: StartOptions<'_>,
    ) -> Result<Json, String> {
        sequencer.set_trace_enabled(false);
        sequencer.condition_mode = options.condition_mode;
        // Start consumes deliveries only on success, unlike the other turn methods.
        self.deliveries.consume(
            sequencer
                .start(options.entry, options.primary, options.secondary)
                .map_err(|error| error.error.message)?,
            sequencer.script(),
        );
        self.deliveries.prepare(&mut self.policy, &mut sequencer)?;
        self.sequencer = Some(sequencer);
        self.serialize_state(None, None)
    }

    fn serialize_state(
        &mut self,
        snapshot: Option<String>,
        script_changed: Option<bool>,
    ) -> Result<Json, String> {
        let Some(seq) = self.sequencer.as_mut() else {
            return Ok(Json::object([
                ("status", "NotStarted".into()),
                ("presentationId", 0.into()),
            ]));
        };
        let reset = self.changes.needs_reset(seq, self.cursor);
        let changes = if self.cursor.is_some() {
            Some(self.changes.project(seq, reset, true)?)
        } else {
            self.changes = state::StateChanges::default();
            None
        };
        let shape = StateJson::new(seq.script());
        let mut json = if let Some(state) = changes {
            Json::object([("changes", state)])
        } else {
            Json::object([
                ("status", state::status_name(seq.status()).into()),
                ("sessionId", seq.current_session_id().into()),
                ("presentationId", seq.current_presentation_id().into()),
                (
                    "payload",
                    optional(seq.current_payload(), |value| shape.payload(value)),
                ),
                (
                    "choice",
                    optional(seq.current_choice(), |value| shape.choice(value)),
                ),
                (
                    "activePresentations",
                    array(&seq.get_active_presentations(), |value| {
                        shape.presentation(value)
                    }),
                ),
                (
                    "retainedPresentations",
                    array(&seq.get_retained_presentations(), |value| {
                        shape.presentation(value)
                    }),
                ),
                (
                    "evaluationRequests",
                    array(seq.get_pending_evaluations(), state::evaluation),
                ),
                (
                    "pendingClockGates",
                    array(&seq.get_pending_clock_gates(), state::clock_gate),
                ),
                ("clocks", array(&seq.get_clocks(), state::clock)),
                (
                    "requestedLanguage",
                    optional(seq.requested_language(), Json::from),
                ),
                (
                    "secondaryLanguage",
                    optional(seq.secondary_language(), Json::from),
                ),
                (
                    "defaultLanguage",
                    optional(seq.default_language(), Json::from),
                ),
                (
                    "visitedItems",
                    array(seq.visited_item_ids(), |id| id.as_str().into()),
                ),
                ("callStackDepth", seq.call_stack_depth().into()),
                (
                    "autoPolicy",
                    optional(seq.active_auto_policy(), state::auto_policy),
                ),
            ])
        };
        let d = &mut self.deliveries;
        fn tail<T>(values: &[T], count: usize, reset: bool) -> &[T] {
            if reset {
                values
            } else {
                &values[values.len().saturating_sub(count)..]
            }
        }
        // Each dispatch contains at least one tag. The last 50 groups
        // therefore also contain the last 50 individual tags.
        let lane_tags = tail(&d.lane_tags, d.appended[0], reset);
        let mut tags = Vec::new();
        for group in lane_tags.iter().rev() {
            tags.extend(group.tags.iter().rev().take(50 - tags.len()).copied());
        }
        tags.reverse();
        if let Json::Object(fields) = &mut json {
            fields.extend(
                [
                    ("outputEvents", array(&d.outputs, |v| shape.output(v))),
                    (
                        "deliveryEvents",
                        array(&d.events, |event| event.project(&shape)),
                    ),
                    (
                        "clockResetRequests",
                        array(&d.clock_resets, state::clock_reset),
                    ),
                    ("recentTags", shape.tags(&tags)),
                    ("recentLaneTags", array(lane_tags, |v| shape.lane_tags(v))),
                    (
                        "diagnostics",
                        array(
                            tail(&d.diagnostics, d.appended[1], reset),
                            state::diagnostic,
                        ),
                    ),
                    ("snapshot", optional(snapshot, Json::from)),
                    ("scriptChanged", optional(script_changed, Json::from)),
                ]
                .map(|(key, value)| (key.to_owned(), value)),
            );
        }
        d.displays.project(&mut json, &self.policy, seq);
        let reply = shape.finish(json);
        if reply.is_ok() {
            d.outputs.clear();
            d.events.clear();
            d.clock_resets.clear();
            d.appended = [0; 2];
        }
        reply
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Method {
    Observe,
    ReleaseOutput,
    #[cfg(feature = "snapshots")]
    ExportSnapshot,
    #[cfg(feature = "snapshots")]
    RestoreSnapshot,
    Printed,
    Click,
    RequestAdvance,
    Tick,
    Step,
    Choice,
    Break,
    SetLanguage,
    SetSecondaryLanguage,
    ReportClockPosition,
    AdvanceClocks,
    ProvideEvaluations,
    Start,
}

impl Method {
    #[cfg_attr(feature = "compact-reader", inline(never))]
    fn parse(name: &str) -> Result<Self, String> {
        Ok(match name {
            "observe" => Self::Observe,
            "releaseOutput" => Self::ReleaseOutput,
            #[cfg(feature = "snapshots")]
            "exportSnapshot" => Self::ExportSnapshot,
            #[cfg(feature = "snapshots")]
            "restoreSnapshot" => Self::RestoreSnapshot,
            "printed" => Self::Printed,
            "click" => Self::Click,
            "requestAdvance" => Self::RequestAdvance,
            "tick" => Self::Tick,
            "step" => Self::Step,
            "choice" => Self::Choice,
            "break" => Self::Break,
            "setLanguage" => Self::SetLanguage,
            "setSecondaryLanguage" => Self::SetSecondaryLanguage,
            "reportClockPosition" => Self::ReportClockPosition,
            "advanceClocks" => Self::AdvanceClocks,
            "provideEvaluations" => Self::ProvideEvaluations,
            "start" => Self::Start,
            _ => {
                let mut message = String::from("Unknown session method: ");
                message.push_str(name);
                message.push('.');
                return Err(message);
            }
        })
    }
}

type SourcePositions = Vec<(String, Option<f64>)>;

struct StartOptions<'a> {
    primary: Option<&'a str>,
    entry: Option<&'a str>,
    secondary: Option<&'a str>,
    condition_mode: UnknownConditionMode,
}

impl<'a> StartOptions<'a> {
    fn parse(args: &Args<'a>) -> Result<Self, String> {
        Ok(Self {
            primary: args.optional_string(0)?,
            entry: args.optional_string(1)?,
            secondary: args.optional_string(2)?,
            condition_mode: match args.optional_integer(3)?.unwrap_or(1) {
                0 => UnknownConditionMode::AskHost,
                1 => UnknownConditionMode::TreatUnknownAsTrue,
                _ => UnknownConditionMode::TreatUnknownAsFalse,
            },
        })
    }
}

struct Args<'a>(&'a [Json]);

impl<'a> Args<'a> {
    fn get(&self, index: usize) -> Option<&'a Json> {
        self.0.get(index).filter(|value| **value != Json::Null)
    }

    fn optional_string(&self, index: usize) -> Result<Option<&'a str>, String> {
        self.get(index)
            .map(|value| {
                value
                    .as_str()
                    .ok_or_else(|| argument_error(index, "a string"))
            })
            .transpose()
    }

    fn string(&self, index: usize) -> Result<&'a str, String> {
        self.optional_string(index)?
            .ok_or_else(|| argument_error(index, "a string"))
    }

    fn optional_number(&self, index: usize) -> Result<Option<f64>, String> {
        self.get(index)
            .map(|value| json_number(value).ok_or_else(|| argument_error(index, "a number")))
            .transpose()
    }

    fn number(&self, index: usize) -> Result<f64, String> {
        self.optional_number(index)?
            .ok_or_else(|| argument_error(index, "a number"))
    }

    fn optional_integer(&self, index: usize) -> Result<Option<i64>, String> {
        self.get(index)
            .map(|value| {
                if let Json::Number(value) = value {
                    return value
                        .parse()
                        .map_err(|_| argument_error(index, "an integer"));
                }
                Err(argument_error(index, "an integer"))
            })
            .transpose()
    }

    #[cfg_attr(feature = "compact-reader", inline(never))]
    fn token(&self, index: usize) -> Result<PresentationToken, String> {
        Ok(PresentationToken {
            presentation_id: self.optional_integer(index)?.unwrap_or_default(),
            session_id: self.optional_string(index + 1)?.map(str::to_owned),
        })
    }

    fn object(&self, index: usize) -> Result<Option<&'a [(String, Json)]>, String> {
        match self.get(index) {
            None => Ok(None),
            Some(Json::Object(entries)) => Ok(Some(entries)),
            _ => Err(argument_error(index, "an object")),
        }
    }

    fn sources(&self, index: usize) -> Result<Option<SourcePositions>, String> {
        self.object(index)?
            .map(|entries| {
                entries
                    .iter()
                    .map(|(key, value)| {
                        let position = if *value == Json::Null {
                            None
                        } else {
                            Some(json_number(value).ok_or_else(|| {
                                argument_error(
                                    index,
                                    "source positions with numeric or null values",
                                )
                            })?)
                        };
                        Ok((key.clone(), position))
                    })
                    .collect()
            })
            .transpose()
    }

    fn answers(&self, index: usize) -> Result<Option<Vec<(i64, bool)>>, String> {
        self.object(index)?
            .map(|entries| {
                entries
                    .iter()
                    .map(|(key, value)| match (key.parse(), value) {
                        (Ok(id), Json::Bool(answer)) => Ok((id, *answer)),
                        _ => Err(argument_error(index, "integer IDs with boolean answers")),
                    })
                    .collect()
            })
            .transpose()
    }
}

fn argument_error(index: usize, expected: &str) -> String {
    let mut message = String::from("Session argument ");
    message.push_str(&(index + 1).to_string());
    message.push_str(" requires ");
    message.push_str(expected);
    message.push('.');
    message
}

fn json_number(value: &Json) -> Option<f64> {
    match value {
        Json::Number(value) => value.parse().ok(),
        _ => None,
    }
}
