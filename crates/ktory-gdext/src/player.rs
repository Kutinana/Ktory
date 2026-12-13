use std::collections::VecDeque;

use godot::classes::{INode, Node};
use godot::prelude::*;
use ktory_core::runtime::{
    DisplayLifetimeController, ExecutionStatus, LanguageRefreshChange,
    MultiTrackPresentationController, OperationResult, PresentationDeliveryKind,
    PresentationOperationResult, PresentationToken, RuntimeErrorKind, Sequencer, StepType,
    StoryOutput, StoryOutputKind, TraceKind, TurnDeliveryKind, TurnResult,
};

use crate::{
    payload,
    script::{KtoryScript, StorySource},
    session::{new_sequencer, new_sequencer_from_script, restored_reply, snapshot_reply},
};

const COMMANDS_PER_BATCH: usize = 64;

#[derive(GodotClass)]
#[class(init, base = Node)]
pub(crate) struct KtoryPlayer {
    #[export]
    story: Option<Gd<KtoryScript>>,
    #[export]
    entry_label: GString,
    #[export]
    primary_language: GString,
    #[export]
    secondary_language: GString,
    #[export]
    play_on_ready: bool,
    #[export]
    #[init(val = true)]
    auto_complete_printing: bool,
    #[export]
    manual_tick: bool,
    #[export]
    stage_enabled: bool,
    #[export]
    reduce_stage_motion: bool,

    runtime: Option<PlayerRuntime>,
    commands: VecDeque<Command>,
    dispatching: bool,
    base_node: Base<Node>,
}

#[godot_api]
impl INode for KtoryPlayer {
    fn ready(&mut self) {
        if self.play_on_ready && self.runtime.is_none() {
            self.play();
        }
    }

    fn process(&mut self, delta: f64) {
        if !self.manual_tick && (self.runtime.is_some() || !self.commands.is_empty()) {
            self.tick(delta);
        }
    }

    fn exit_tree(&mut self) {
        self.stop();
    }
}

#[godot_api]
impl KtoryPlayer {
    #[signal]
    fn stage_frame(frame: VarDictionary);
    #[signal]
    fn stage_skip();
    #[signal]
    fn stage_started();
    #[signal]
    fn line_shown(track_id: GString, line: VarDictionary);
    #[signal]
    fn line_refreshed(track_id: GString, line: VarDictionary);
    #[signal]
    fn line_hidden(track_id: GString);
    #[signal]
    fn choices_presented(choice: VarDictionary);
    #[signal]
    fn tags_dispatched(dispatch: VarDictionary);
    #[signal]
    fn evaluation_requested(requests: VarArray);
    #[signal]
    fn clock_reset_requested(source_name: GString);
    #[signal]
    fn fast_forward_requested(track_id: GString, token: VarDictionary);
    #[signal]
    fn completed();
    #[signal]
    fn stopped();
    #[signal]
    fn error(message: GString);

    #[func]
    fn play(&mut self) {
        let Some(story) = &self.story else {
            self.send(Command::Invalid(
                "Assign a KtoryScript to story before calling play().".into(),
            ));
            return;
        };
        let source = story.bind().story_source();
        let command = decoded(source, |source| Command::Start {
            source,
            entry: self.entry_label.to_string(),
            primary: self.primary_language.clone(),
            secondary: self.secondary_language.clone(),
        });
        self.send(command);
    }

    #[func]
    fn start(
        &mut self,
        source: GString,
        #[opt(default = "")] entry: GString,
        #[opt(default = "")] primary: GString,
        #[opt(default = "")] secondary: GString,
    ) {
        self.send(Command::Start {
            source: StorySource::Single(source.to_string()),
            entry: entry.to_string(),
            primary,
            secondary,
        });
    }

    #[func]
    fn stop(&mut self) {
        self.send(Command::Stop);
    }

    #[func]
    fn current_token(&self) -> VarDictionary {
        self.runtime
            .as_ref()
            .map_or_else(VarDictionary::new, |runtime| {
                payload::token(&runtime.seq.current_presentation_token())
            })
    }

    #[func]
    fn save_snapshot(&self) -> VarDictionary {
        if self.dispatching {
            return payload::error("Saving requires an idle player.");
        }
        let Some(runtime) = &self.runtime else {
            return payload::error("No script is loaded.");
        };
        snapshot_reply(&runtime.seq)
    }

    #[func]
    fn load_snapshot(
        &mut self,
        snapshot: GString,
        #[opt(default = "")] source: GString,
        #[opt(default = "")] primary: GString,
        #[opt(default = "")] secondary: GString,
        #[opt(default = "")] stage_state: GString,
    ) -> VarDictionary {
        if self.dispatching {
            return payload::error("Loading requires an idle player.");
        }
        let (primary, secondary) = if primary.is_empty() && secondary.is_empty() {
            (
                self.primary_language.clone(),
                self.secondary_language.clone(),
            )
        } else {
            (primary, secondary)
        };
        self.restore_snapshot(
            &snapshot.to_string(),
            &source.to_string(),
            primary,
            secondary,
            &stage_state.to_string(),
        )
        .unwrap_or_else(|error| payload::error(&error))
    }

    #[func]
    fn advance(&mut self, token: VarDictionary) {
        self.send(decoded(payload::parse_token(&token), Command::Advance));
    }

    #[func]
    fn notify_printing_finished(&mut self, token: VarDictionary) {
        self.send(decoded(
            payload::parse_token(&token),
            Command::FinishPrinting,
        ));
    }

    #[func]
    fn submit_choice(&mut self, option_id: GString, token: VarDictionary) {
        self.send(decoded(payload::parse_token(&token), |token| {
            Command::Choice(option_id.to_string(), token)
        }));
    }

    #[func]
    fn update_clocks(&mut self, session_id: GString, samples: VarDictionary) {
        self.send(decoded(payload::clock_samples(&samples), |samples| {
            Command::Clocks(session_id.to_string(), samples)
        }));
    }

    #[func]
    fn provide_evaluations(&mut self, session_id: GString, answers: VarDictionary) {
        self.send(decoded(payload::answers(&answers), |answers| {
            Command::Evaluations(session_id.to_string(), answers)
        }));
    }

    #[func]
    fn set_languages(&mut self, primary: GString, #[opt(default = "")] secondary: GString) {
        self.send(Command::Languages(primary, secondary));
    }

    #[func]
    fn tick(&mut self, delta: f64) {
        self.send(Command::Tick(delta));
    }
}

enum Command {
    Start {
        source: StorySource,
        entry: String,
        primary: GString,
        secondary: GString,
    },
    Stop,
    Advance(PresentationToken),
    FinishPrinting(PresentationToken),
    Choice(String, PresentationToken),
    Clocks(String, Vec<(String, Option<f64>)>),
    Evaluations(String, Vec<(i64, bool)>),
    Languages(GString, GString),
    Tick(f64),
    TickPresentation(f64, PresentationToken),
    DrainAdvance,
    Invalid(String),
}

fn decoded<T>(value: Result<T, String>, make: impl FnOnce(T) -> Command) -> Command {
    match value {
        Ok(value) => make(value),
        Err(message) => Command::Invalid(message),
    }
}

enum Event {
    Stage(VarDictionary),
    StageSkip,
    StageStarted,
    LineShown(String, VarDictionary),
    LineRefreshed(String, VarDictionary),
    LineHidden(String),
    Choices(VarDictionary),
    Tags(VarDictionary),
    Evaluations(VarArray),
    ClockReset(String),
    FastForward(String, PresentationToken),
    Completed,
    Stopped,
    Error(String),
}

impl Event {
    fn emit(self, node: &mut Node) {
        let (signal, arguments): (&str, &[Variant]) = match self {
            Self::Stage(frame) => ("stage_frame", &[frame.to_variant()]),
            Self::StageSkip => ("stage_skip", &[]),
            Self::StageStarted => ("stage_started", &[]),
            Self::LineShown(track, line) => {
                ("line_shown", &[track.to_variant(), line.to_variant()])
            }
            Self::LineRefreshed(track, line) => {
                ("line_refreshed", &[track.to_variant(), line.to_variant()])
            }
            Self::LineHidden(track) => ("line_hidden", &[track.to_variant()]),
            Self::Choices(choice) => ("choices_presented", &[choice.to_variant()]),
            Self::Tags(dispatch) => ("tags_dispatched", &[dispatch.to_variant()]),
            Self::Evaluations(requests) => ("evaluation_requested", &[requests.to_variant()]),
            Self::ClockReset(name) => ("clock_reset_requested", &[name.to_variant()]),
            Self::FastForward(track, token) => (
                "fast_forward_requested",
                &[track.to_variant(), payload::token(&token).to_variant()],
            ),
            Self::Completed => ("completed", &[]),
            Self::Stopped => ("stopped", &[]),
            Self::Error(message) => ("error", &[message.to_variant()]),
        };
        node.emit_signal(signal, arguments);
    }
}

impl KtoryPlayer {
    fn restore_snapshot(
        &mut self,
        snapshot: &str,
        source: &str,
        primary: GString,
        secondary: GString,
        stage_state: &str,
    ) -> Result<VarDictionary, String> {
        let sequencer = if !source.is_empty() {
            new_sequencer(source)?
        } else if let Some(runtime) = &self.runtime {
            new_sequencer_from_script(runtime.seq.script().clone())?
        } else if let Some(story) = &self.story {
            story
                .bind()
                .story_source()?
                .sequencer(locale(&self.entry_label.to_string()))?
        } else {
            return Err(
                "Assign a KtoryScript to story or supply script source to load a snapshot.".into(),
            );
        };

        // Validate and prepare the replacement before changing the player's live state.
        let mut runtime = PlayerRuntime::new(sequencer);
        if self.stage_enabled {
            runtime.enable_stage(self.reduce_stage_motion, stage_state)?;
        }
        runtime
            .seq
            .set_language_output(locale(&primary.to_string()), locale(&secondary.to_string()))
            .map_err(|error| error.error.message)?;
        let restored = runtime
            .seq
            .restore_snapshot(snapshot)
            .map_err(|error| error.message)?;
        let reply = restored_reply(&runtime.seq, &restored);
        let mut restored_events = Vec::new();
        runtime.deliver_turn(restored.turn, &mut restored_events);
        runtime.prepare(&mut restored_events)?;

        let mut events = Vec::new();
        self.clear(&mut events);
        self.commands.clear();
        self.runtime = Some(runtime);
        self.primary_language = primary;
        self.secondary_language = secondary;
        // A restore re-delivers presentation only. Process listener commands and automatic
        // advances on the next drive, after the host has received the result.
        self.dispatching = true;
        for event in events.into_iter().chain(restored_events) {
            event.emit(&mut self.base_mut());
        }
        self.dispatching = false;
        Ok(reply)
    }

    fn send(&mut self, command: Command) {
        self.commands.push_back(command);
        if self.dispatching {
            return;
        }
        self.dispatching = true;
        // A signal listener can submit a reply immediately. Hold it until the current
        // ordered batch is delivered, then run it ahead of automatic advances.
        for _ in 0..COMMANDS_PER_BATCH {
            let Some(command) = self
                .commands
                .pop_front()
                .or_else(|| self.next_automatic_command())
            else {
                break;
            };
            let mut events = Vec::new();
            if let Err(error) = self.apply(command, &mut events) {
                self.clear(&mut events);
                events.push(Event::Error(error));
            }
            for event in events {
                // Keep the guard alive across signal emission so the binding can re-enter.
                event.emit(&mut self.base_mut());
            }
        }
        self.dispatching = false;
        if !self.commands.is_empty()
            || self.runtime.as_ref().is_some_and(|runtime| {
                !runtime.pending_presentation_ticks.is_empty()
                    || (self.auto_complete_printing && !runtime.new_displays.is_empty())
                    || runtime.policy.has_deferred_advance()
            })
        {
            godot_warn!(
                "KtoryPlayer reached the command batch limit of {COMMANDS_PER_BATCH}. Pending work will resume on the next tick or player command."
            );
        }
    }

    fn next_automatic_command(&mut self) -> Option<Command> {
        let runtime = self.runtime.as_mut()?;
        if let Some((delta, token)) = runtime.pending_presentation_ticks.pop_front() {
            return Some(Command::TickPresentation(delta, token));
        }
        if self.auto_complete_printing {
            if let Some(token) = runtime.new_displays.pop_front() {
                return Some(Command::FinishPrinting(token));
            }
        } else {
            runtime.new_displays.clear();
        }
        runtime
            .policy
            .has_deferred_advance()
            .then_some(Command::DrainAdvance)
    }

    fn clear(&mut self, events: &mut Vec<Event>) -> bool {
        let Some(runtime) = self.runtime.take() else {
            return false;
        };
        events.extend(
            runtime
                .displays
                .into_iter()
                .map(|display| Event::LineHidden(display.track)),
        );
        true
    }

    fn apply(&mut self, command: Command, events: &mut Vec<Event>) -> Result<(), String> {
        match command {
            Command::Start {
                source,
                entry,
                primary,
                secondary,
            } => {
                self.clear(events);
                let mut runtime = PlayerRuntime::new(source.sequencer(locale(&entry))?);
                if self.stage_enabled {
                    runtime.enable_stage(self.reduce_stage_motion, "")?;
                    events.push(Event::StageStarted);
                }
                let turn = runtime.seq.start(
                    locale(&entry),
                    locale(&primary.to_string()),
                    locale(&secondary.to_string()),
                );
                self.runtime = Some(runtime);
                self.primary_language = primary;
                self.secondary_language = secondary;
                if let Some(runtime) = &mut self.runtime {
                    runtime.consume_operation(turn, events)?;
                    runtime.prepare(events)?;
                }
            }
            Command::Stop => {
                if self.clear(events) {
                    events.push(Event::Stopped);
                }
            }
            Command::Invalid(message) => {
                events.push(Event::Error(message));
            }
            Command::Languages(primary, secondary) => {
                if let Some(runtime) = &mut self.runtime {
                    let turn = runtime.seq.set_language_output(
                        locale(&primary.to_string()),
                        locale(&secondary.to_string()),
                    );
                    runtime.consume_operation(turn, events)?;
                    let refresh = runtime.policy.refresh_language(&runtime.seq, false, true);
                    runtime.consume_policy(Ok(refresh), events)?;
                }
                self.primary_language = primary;
                self.secondary_language = secondary;
            }
            command => {
                if let Some(runtime) = &mut self.runtime {
                    runtime.apply(command, events)?;
                }
            }
        }
        Ok(())
    }
}

fn locale(value: &str) -> Option<&str> {
    let value = value.trim();
    (!value.is_empty()).then_some(value)
}

struct Display {
    track: String,
    lifetime: DisplayLifetimeController,
    printing_finished: bool,
}

struct PlayerRuntime {
    seq: Sequencer,
    stage: Option<ktory_bridge::stage::StageStateReducer>,
    policy: MultiTrackPresentationController,
    displays: Vec<Display>,
    new_displays: VecDeque<PresentationToken>,
    pending_presentation_ticks: VecDeque<(f64, PresentationToken)>,
}

impl PlayerRuntime {
    fn new(mut seq: Sequencer) -> Self {
        seq.set_trace_enabled(false);
        let mut policy = MultiTrackPresentationController::default();
        policy.max_advances_per_batch = 1;
        Self {
            seq,
            policy,
            stage: None,
            displays: Vec::new(),
            new_displays: VecDeque::new(),
            pending_presentation_ticks: VecDeque::new(),
        }
    }

    fn enable_stage(&mut self, reduced: bool, state: &str) -> Result<(), String> {
        self.stage = Some(if state.is_empty() {
            Default::default()
        } else {
            ktory_bridge::stage::StageStateReducer::restore(state)?
        });
        self.policy.directive_timing = (!reduced).then_some(ktory_bridge::stage::timing);
        Ok(())
    }

    fn apply(&mut self, command: Command, events: &mut Vec<Event>) -> Result<(), String> {
        match command {
            Command::Advance(token) => {
                if self.stage.is_some()
                    && self.policy.get_controller("root").is_some_and(|p| {
                        p.current_presentation_token() == &token
                            && p.can_handle_user_click(&self.seq)
                    })
                {
                    events.push(Event::StageSkip);
                }
                let result = self.policy.handle_user_click(&mut self.seq, &token);
                self.consume_policy(result, events)
            }
            Command::FinishPrinting(token) => {
                if self.finish_display(&token, events)
                    && self.seq.matches_current_presentation(&token)
                {
                    let result = self.policy.notify_printing_finished(&mut self.seq, &token);
                    self.consume_policy(result, events)?;
                }
                Ok(())
            }
            Command::Choice(id, token) => {
                let current = self.seq.current_presentation_token() == token;
                let result = self.seq.submit_choice_with_token(&id, &token);
                if self.stage.is_some()
                    && current
                    && result.is_ok()
                    && self.seq.current_presentation_token() != token
                {
                    events.push(Event::StageSkip);
                }
                self.consume_operation(result, events)?;
                self.prepare(events)
            }
            Command::Clocks(session_id, samples) => {
                let result = self.seq.update_clocks(0.0, Some(&samples), &session_id);
                self.consume_operation(result, events)?;
                self.prepare(events)
            }
            Command::Evaluations(session_id, answers) => {
                let result = self.seq.provide_evaluations(&session_id, Some(&answers));
                self.consume_operation(result, events)?;
                self.prepare(events)
            }
            Command::Tick(delta) => self.tick(delta, events),
            Command::TickPresentation(delta, token) => {
                if self.seq.matches_current_presentation(&token) {
                    let result = self
                        .policy
                        .update_presentation(&mut self.seq, delta, &token);
                    self.consume_policy(result, events)?;
                }
                Ok(())
            }
            Command::DrainAdvance => {
                let result = self.policy.synchronize(&mut self.seq);
                self.consume_policy(result, events)
            }
            _ => unreachable!("player-wide commands are handled before runtime commands"),
        }
    }

    fn tick(&mut self, delta: f64, events: &mut Vec<Event>) -> Result<(), String> {
        if !delta.is_finite() || delta < 0.0 {
            events.push(Event::Error(
                "Tick requires a finite, non-negative delta.".into(),
            ));
            return Ok(());
        }
        // Deliver time only to displays and inputs that existed before this tick.
        let mut expired = Vec::new();
        for display in &mut self.displays {
            let result = display
                .lifetime
                .update(delta)
                .map_err(|error| error.to_string())?;
            if hide_requested(&result) {
                expired.push(display.lifetime.token().clone());
            }
        }
        for token in expired {
            self.hide_token(&token, events);
        }
        if self.seq.status() != ExecutionStatus::Completed {
            let old_main = self.seq.current_presentation_token();
            let result = self.seq.update_clocks(delta, None, old_main.session_id());
            self.consume_operation(result, events)?;
            self.prepare(events)?;
            if self.seq.matches_current_presentation(&old_main) {
                // Reset and tag listeners can publish new clock samples before Main advances.
                self.pending_presentation_ticks.push_back((delta, old_main));
            }
        }
        Ok(())
    }

    fn prepare(&mut self, events: &mut Vec<Event>) -> Result<(), String> {
        let result = self.policy.prepare_current_presentation(&mut self.seq);
        self.consume_policy(result, events)
    }

    fn consume_policy(
        &mut self,
        result: PresentationOperationResult,
        events: &mut Vec<Event>,
    ) -> Result<(), String> {
        match result {
            Ok(result) => self.deliver_policy(result, events),
            Err(error) => {
                let message = error.error.message.clone();
                if let Some(result) = error.presentation {
                    self.deliver_policy(result, events);
                }
                if let Some(turn) = error.turn {
                    self.deliver_turn(turn, events);
                }
                return Err(message);
            }
        }
        Ok(())
    }

    fn deliver_policy(
        &mut self,
        result: ktory_core::runtime::PresentationResult,
        events: &mut Vec<Event>,
    ) {
        for delivery in result.deliveries {
            match delivery.kind {
                PresentationDeliveryKind::TurnCompleted(turn) => self.deliver_turn(*turn, events),
                PresentationDeliveryKind::FastForwardRequested(_) => {
                    if let Some(display) = self
                        .displays
                        .iter()
                        .find(|display| display.lifetime.token() == &delivery.token)
                    {
                        events.push(Event::FastForward(
                            display.track.clone(),
                            delivery.token.clone(),
                        ));
                        self.finish_display(&delivery.token, events);
                    }
                }
                _ => {}
            }
        }
    }

    fn consume_operation(
        &mut self,
        result: OperationResult,
        events: &mut Vec<Event>,
    ) -> Result<(), String> {
        match result {
            Ok(turn) => {
                self.deliver_turn(turn, events);
                Ok(())
            }
            Err(error) => {
                let message = error.error.message.clone();
                self.deliver_turn(error.turn, events);
                if error.error.kind == RuntimeErrorKind::Argument {
                    events.push(Event::Error(message));
                    return Ok(());
                }
                Err(message)
            }
        }
    }

    fn deliver_turn(&mut self, turn: TurnResult, events: &mut Vec<Event>) {
        let mut completed = false;
        let mut frames = self
            .stage
            .as_mut()
            .map(|stage| stage.frames(self.seq.script(), &turn));
        for (index, delivery) in turn.deliveries.iter().enumerate() {
            if let Some(frame) = frames.as_mut().and_then(|f| f.remove(&index)) {
                events.push(Event::Stage(payload::dictionary(frame)));
            }
            match delivery.kind {
                TurnDeliveryKind::Output => {
                    let output = &turn.outputs[delivery.index];
                    if output.kind == StoryOutputKind::SessionEnded {
                        completed = true;
                    } else {
                        self.render(output, events);
                    }
                }
                TurnDeliveryKind::LaneTags => {
                    let dispatch = &turn.lane_tag_dispatches[delivery.index];
                    events.push(Event::Tags(payload::tags(self.seq.script(), dispatch)));
                }
                TurnDeliveryKind::ClockReset => {
                    let reset = &turn.clock_reset_requests[delivery.index];
                    events.push(Event::ClockReset(reset.source_name.clone()));
                }
                TurnDeliveryKind::Diagnostic => {
                    let diagnostic = &turn.diagnostics[delivery.index];
                    if diagnostic.kind == TraceKind::Warning {
                        godot_warn!(
                            "Ktory line {}: {}",
                            diagnostic.line_number,
                            diagnostic.message
                        );
                    }
                }
            }
        }
        if !turn.evaluation_requests.is_empty() {
            events.push(Event::Evaluations(payload::evaluations(
                &turn.evaluation_requests,
            )));
        }
        if completed {
            events.push(Event::Completed);
        }
    }

    fn render(&mut self, output: &StoryOutput, events: &mut Vec<Event>) {
        if output.kind == StoryOutputKind::TrackEnded {
            return;
        }
        let refresh = output.kind == StoryOutputKind::LanguageRefresh;
        let existing = self
            .displays
            .iter()
            .position(|display| display.track == output.track_id);
        if !refresh {
            if let Some(index) = existing {
                self.hide_display(index, events);
            }
        }
        if let Some(choice) = &output.choice {
            if !refresh || output.language_change != LanguageRefreshChange::Unchanged {
                events.push(Event::Choices(payload::choice(
                    self.seq.script(),
                    choice,
                    &output.token,
                )));
            }
        }
        let Some(line) = output
            .payload
            .as_ref()
            .filter(|line| line.step_type == StepType::Text && line.has_display_text())
        else {
            return;
        };
        if refresh {
            if existing.is_some_and(|index| self.displays[index].lifetime.token() == &output.token)
                && output.language_change != LanguageRefreshChange::Unchanged
            {
                events.push(Event::LineRefreshed(
                    output.track_id.clone(),
                    self.describe_line(output, line),
                ));
                if output.language_change == LanguageRefreshChange::PrimaryChanged {
                    self.finish_display(&output.token, events);
                }
            }
        } else {
            let mut lifetime = DisplayLifetimeController::default();
            let lifetime_result = lifetime.show(self.seq.script(), line, &output.token);
            self.displays.push(Display {
                track: output.track_id.clone(),
                lifetime,
                printing_finished: false,
            });
            events.push(Event::LineShown(
                output.track_id.clone(),
                self.describe_line(output, line),
            ));
            if hide_requested(&lifetime_result) {
                self.hide_token(&output.token, events);
            } else {
                self.new_displays.push_back(output.token.clone());
            }
        }
    }

    fn describe_line(
        &self,
        output: &StoryOutput,
        line: &ktory_core::runtime::TextPayload,
    ) -> VarDictionary {
        let mut result = payload::line(self.seq.script(), line, &output.token);
        result.set(
            "trackName",
            &output
                .track_name
                .as_deref()
                .map_or_else(Variant::nil, |value| value.to_variant()),
        );
        result.set("isMain", &output.is_main.to_variant());
        result.set(
            "languageChange",
            &(output.language_change as u32).to_variant(),
        );
        result
    }

    fn finish_display(&mut self, token: &PresentationToken, events: &mut Vec<Event>) -> bool {
        let Some(display) = self
            .displays
            .iter_mut()
            .find(|display| display.lifetime.token() == token)
        else {
            return false;
        };
        if display.printing_finished {
            return false;
        }
        display.printing_finished = true;
        if hide_requested(&display.lifetime.notify_printing_finished(token)) {
            self.hide_token(token, events);
        }
        true
    }

    fn hide_token(&mut self, token: &PresentationToken, events: &mut Vec<Event>) {
        if let Some(index) = self
            .displays
            .iter()
            .position(|display| display.lifetime.token() == token)
        {
            self.hide_display(index, events);
        }
    }

    fn hide_display(&mut self, index: usize, events: &mut Vec<Event>) {
        let display = self.displays.remove(index);
        let token = display.lifetime.token();
        self.new_displays.retain(|queued| queued != token);
        events.push(Event::LineHidden(display.track));
        let _ = self.seq.release_output(token);
    }
}

fn hide_requested(result: &ktory_core::runtime::PresentationResult) -> bool {
    result
        .deliveries
        .iter()
        .any(|delivery| matches!(delivery.kind, PresentationDeliveryKind::HideRequested))
}
