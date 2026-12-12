//! Host-driven timing and display policies for sequencer presentations.

mod multi;

pub use multi::MultiTrackPresentationController;

use super::language::same_display;
use super::{
    ExecutionStatus, LanePresentation, OperationError, PresentationToken, ResolvedLocalizedValue,
    ResolvedTextSegment, RuntimeError, Sequencer, StepType, TextPayload, TurnResult, ROOT,
};
use crate::ast::{get_ci, Script, Tag, TagValue};
use crate::dotnet::{eq_ci, parse_f64};
use crate::locale::primary_subtag;
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PresentationPhase {
    #[default]
    Idle,
    Printing,
    Holding,
    Completed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AutoAdvanceSource {
    #[default]
    None,
    Directive,
    AutoRegion,
    Next,
}

/// One notification at its original position in a synchronous presentation operation.
#[derive(Debug, Clone)]
pub struct PresentationDelivery {
    pub token: PresentationToken,
    pub kind: PresentationDeliveryKind,
}

#[derive(Debug, Clone)]
pub enum PresentationDeliveryKind {
    AdvanceRequested,
    FastForwardRequested(ExecutionStatus),
    HideRequested,
    LanguageRefreshed,
    BeatChanged {
        status: ExecutionStatus,
        presentations: Vec<LanePresentation>,
    },
    PresentationsChanged {
        status: ExecutionStatus,
        presentations: Vec<LanePresentation>,
    },
    TurnCompleted(Box<TurnResult>),
    BatchAdvanceLimitReached(i32),
}

#[derive(Debug, Clone, Default)]
pub struct PresentationResult {
    pub deliveries: Vec<PresentationDelivery>,
}

impl PresentationResult {
    fn push(&mut self, token: &PresentationToken, kind: PresentationDeliveryKind) {
        self.deliveries.push(PresentationDelivery {
            token: token.clone(),
            kind,
        });
    }

    fn turn(&mut self, token: &PresentationToken, turn: TurnResult) {
        self.push(
            token,
            PresentationDeliveryKind::TurnCompleted(Box::new(turn)),
        );
    }

    fn ignored(&mut self, session: &Sequencer, operation: &str, token: &PresentationToken) {
        let mut turn = TurnResult::default();
        session.ignore_input(&mut turn, operation, token);
        self.turn(token, turn);
    }

    fn finish(self, outcome: Result<(), Box<OperationError>>) -> PresentationOperationResult {
        match outcome {
            Ok(()) => Ok(self),
            Err(error) => Err(PresentationError::from_turn(*error, Some(self))),
        }
    }
}

/// A policy operation can fail after delivering notifications or dispatching a partial turn.
#[derive(Debug)]
pub struct PresentationError {
    pub error: RuntimeError,
    pub turn: Option<TurnResult>,
    pub presentation: Option<PresentationResult>,
}

impl PresentationError {
    fn from_turn(error: OperationError, presentation: Option<PresentationResult>) -> Box<Self> {
        let OperationError { error, turn } = error;
        Box::new(Self {
            error,
            turn: Some(turn),
            presentation,
        })
    }

    fn invalid_argument(name: &str) -> Box<Self> {
        Box::new(Self {
            error: RuntimeError::argument(
                name,
                "Specified argument was out of the range of valid values.",
            ),
            turn: None,
            presentation: None,
        })
    }
}

impl fmt::Display for PresentationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.error.fmt(f)
    }
}

impl std::error::Error for PresentationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.error)
    }
}

pub type PresentationOperationResult = Result<PresentationResult, Box<PresentationError>>;

/// Single-lane printing and advance policy. Omitting a token uses the bound beat.
pub struct PresentationController {
    lane_id: Option<String>,
    token: PresentationToken,
    primary_text: Option<ResolvedLocalizedValue>,
    primary_speaker: Option<ResolvedLocalizedValue>,
    phase: PresentationPhase,
    elapsed_in_phase: f64,
    can_fast_forward: bool,
    fast_forward_lock_duration: f64,
    hold_duration: f64,
    auto_advance_on_hold_end: bool,
    auto_advance_source: AutoAdvanceSource,
    minimum_hold_duration: f64,
    auto_advance_duration: f64,
    elapsed_for_auto_advance: f64,
    uses_estimated_wait: bool,
    uses_estimated_auto: bool,
    pending_advance: bool,
    has_deferred_advance: bool,
    pub auto_step_sequencer: bool,
    pub max_auto_advances_per_batch: i32,
}

impl Default for PresentationController {
    fn default() -> Self {
        Self::new(None)
    }
}

impl PresentationController {
    pub fn new(lane_id: Option<String>) -> Self {
        Self {
            lane_id,
            token: PresentationToken::default(),
            primary_text: None,
            primary_speaker: None,
            phase: PresentationPhase::Idle,
            elapsed_in_phase: 0.0,
            can_fast_forward: true,
            fast_forward_lock_duration: 0.0,
            hold_duration: 0.0,
            auto_advance_on_hold_end: false,
            auto_advance_source: AutoAdvanceSource::None,
            minimum_hold_duration: 0.0,
            auto_advance_duration: 0.0,
            elapsed_for_auto_advance: 0.0,
            uses_estimated_wait: false,
            uses_estimated_auto: false,
            pending_advance: false,
            has_deferred_advance: false,
            auto_step_sequencer: true,
            max_auto_advances_per_batch: 64,
        }
    }

    pub fn current_presentation_token(&self) -> &PresentationToken {
        &self.token
    }

    pub fn phase(&self) -> PresentationPhase {
        self.phase
    }

    pub fn elapsed_in_phase(&self) -> f64 {
        self.elapsed_in_phase
    }

    pub fn queued_advance(&self) -> bool {
        false
    }

    pub fn can_fast_forward(&self) -> bool {
        self.can_fast_forward
    }

    pub fn fast_forward_lock_duration(&self) -> f64 {
        self.fast_forward_lock_duration
    }

    pub fn fast_forward_lock_remaining(&self) -> f64 {
        if self.phase != PresentationPhase::Printing || self.can_fast_forward {
            0.0
        } else if self.fast_forward_lock_duration == f64::MAX {
            f64::INFINITY
        } else {
            max(0.0, self.fast_forward_lock_duration - self.elapsed_in_phase)
        }
    }

    pub fn hold_duration(&self) -> f64 {
        self.hold_duration
    }

    pub fn auto_advance_on_hold_end(&self) -> bool {
        self.auto_advance_on_hold_end
    }

    pub fn allow_click_interrupt_hold(&self) -> bool {
        self.elapsed_in_phase >= self.minimum_hold_duration
    }

    pub fn minimum_hold_duration(&self) -> f64 {
        self.minimum_hold_duration
    }

    pub fn minimum_hold_remaining(&self) -> f64 {
        match self.phase {
            PresentationPhase::Printing => self.minimum_hold_duration,
            PresentationPhase::Holding => {
                max(0.0, self.minimum_hold_duration - self.elapsed_in_phase)
            }
            _ => 0.0,
        }
    }

    pub fn auto_advance_duration(&self) -> f64 {
        self.auto_advance_duration
    }

    pub fn auto_advance_remaining(&self) -> f64 {
        if !self.auto_advance_on_hold_end {
            return 0.0;
        }
        match self.phase {
            PresentationPhase::Printing => self.auto_advance_duration,
            PresentationPhase::Holding => max(
                0.0,
                self.auto_advance_duration - self.elapsed_for_auto_advance,
            ),
            _ => 0.0,
        }
    }

    pub fn uses_estimated_wait(&self) -> bool {
        self.uses_estimated_wait
    }

    pub fn uses_estimated_auto(&self) -> bool {
        self.uses_estimated_auto
    }

    pub fn auto_advance_source(&self) -> AutoAdvanceSource {
        self.auto_advance_source
    }

    pub fn can_handle_user_click(&self, session: &Sequencer) -> bool {
        session.matches_current_presentation(&self.token)
            && self.status(session) == ExecutionStatus::SuspendedAtBeat
            && ((self.phase == PresentationPhase::Printing && self.printing_can_skip())
                || (self.phase == PresentationPhase::Holding && self.allow_click_interrupt_hold()))
    }

    pub fn has_deferred_advance(&self) -> bool {
        self.has_deferred_advance
    }

    pub fn setup_for_current_beat(
        &mut self,
        session: &mut Sequencer,
    ) -> PresentationOperationResult {
        self.setup_with_timing(session, None)
    }

    fn setup_with_timing(
        &mut self,
        session: &mut Sequencer,
        timing: Option<multi::DirectiveTiming>,
    ) -> PresentationOperationResult {
        let mut result = PresentationResult::default();
        self.apply_beat_state(session);
        if let Some(timing) = timing {
            if let Some(payload) = self
                .payload(session)
                .filter(|p| p.step_type == StepType::Directive)
            {
                let (auto, minimum) = timing(session.script(), payload);
                validate_delta(auto)?;
                validate_delta(minimum)?;
                self.minimum_hold_duration = self.minimum_hold_duration.max(minimum);
                self.auto_advance_duration = self.auto_advance_duration.max(auto);
                self.hold_duration = self.minimum_hold_duration.max(self.auto_advance_duration);
            }
        }
        let outcome = self.process_advances(session, &mut result);
        result.finish(outcome)
    }

    pub fn refresh_language(
        &mut self,
        session: &Sequencer,
        complete_printing: bool,
    ) -> PresentationResult {
        let mut result = PresentationResult::default();
        if !self.accept_input(session, &self.token, "RefreshLanguage", &mut result) {
            return result;
        }
        if self.status(session) == ExecutionStatus::SuspendedAtBeat {
            if let Some(payload) = self.payload(session) {
                let (text, speaker) = primary_display(payload);
                let changed = !same_display(self.primary_text.as_ref(), Some(text))
                    || !same_display(self.primary_speaker.as_ref(), speaker);
                self.primary_text = Some(text.clone());
                self.primary_speaker = speaker.cloned();
                if changed && payload.step_type != StepType::Directive {
                    match self.phase {
                        PresentationPhase::Printing if complete_printing => {
                            self.setup_hold_phase(session.script(), payload);
                        }
                        PresentationPhase::Printing => {
                            self.configure_hold_timing(session.script(), payload);
                        }
                        PresentationPhase::Holding => self.refresh_hold_timing(payload),
                        _ => {}
                    }
                }
            }
        }
        result.push(&self.token, PresentationDeliveryKind::LanguageRefreshed);
        result
    }

    pub fn refresh_secondary_language(&self, session: &Sequencer) -> PresentationResult {
        let mut result = PresentationResult::default();
        if self.accept_input(
            session,
            &self.token,
            "RefreshSecondaryLanguage",
            &mut result,
        ) {
            result.push(&self.token, PresentationDeliveryKind::LanguageRefreshed);
        }
        result
    }

    pub fn notify_printing_finished(
        &mut self,
        session: &mut Sequencer,
        expected: Option<&PresentationToken>,
    ) -> PresentationOperationResult {
        let mut result = PresentationResult::default();
        let token = expected.unwrap_or(&self.token).clone();
        if self.accept_input(session, &token, "NotifyPrintingFinished", &mut result) {
            let outcome = self.finish_printing(session, &token, &mut result);
            return result.finish(outcome);
        }
        Ok(result)
    }

    pub fn handle_user_click(
        &mut self,
        session: &mut Sequencer,
        expected: Option<&PresentationToken>,
    ) -> PresentationOperationResult {
        let mut result = PresentationResult::default();
        let token = expected.unwrap_or(&self.token).clone();
        if !self.accept_input(session, &token, "HandleUserClick", &mut result) {
            return Ok(result);
        }
        let status = self.status(session);
        if status == ExecutionStatus::AwaitingChoice {
            return Ok(result);
        }
        let outcome = match self.phase {
            PresentationPhase::Printing if self.printing_can_skip() => {
                result.push(
                    &token,
                    PresentationDeliveryKind::FastForwardRequested(status),
                );
                self.finish_printing(session, &token, &mut result)
            }
            PresentationPhase::Holding if self.allow_click_interrupt_hold() => {
                self.request_advance_core(session, &token, &mut result)
            }
            _ => Ok(()),
        };
        result.finish(outcome)
    }

    pub fn update(&mut self, session: &mut Sequencer, delta: f64) -> PresentationOperationResult {
        if matches!(
            self.phase,
            PresentationPhase::Idle | PresentationPhase::Completed
        ) && !self.has_deferred_advance
        {
            return Ok(PresentationResult::default());
        }
        let token = self.token.clone();
        self.update_with_token(session, delta, &token)
    }

    pub fn update_with_token(
        &mut self,
        session: &mut Sequencer,
        delta: f64,
        token: &PresentationToken,
    ) -> PresentationOperationResult {
        let mut result = PresentationResult::default();
        if !self.accept_input(session, token, "Update", &mut result) {
            return Ok(result);
        }
        if self.has_deferred_advance {
            let outcome = self.process_advances(session, &mut result);
            return result.finish(outcome);
        }

        match self.phase {
            PresentationPhase::Idle | PresentationPhase::Completed => return Ok(result),
            PresentationPhase::Printing => {
                self.elapsed_in_phase += delta;
                if !self.can_fast_forward
                    && self.elapsed_in_phase >= self.fast_forward_lock_duration
                {
                    self.can_fast_forward = true;
                }
            }
            PresentationPhase::Holding => {
                self.elapse_hold(delta);
                if self.auto_advance_on_hold_end
                    && self.allow_click_interrupt_hold()
                    && self.elapsed_for_auto_advance >= self.auto_advance_duration
                {
                    let outcome = self.request_advance_core(session, token, &mut result);
                    return result.finish(outcome);
                }
            }
        }
        Ok(result)
    }

    fn elapse_hold(&mut self, delta: f64) {
        self.elapsed_in_phase += delta;
        self.elapsed_for_auto_advance += delta;
    }

    pub fn request_advance(
        &mut self,
        session: &mut Sequencer,
        expected: Option<&PresentationToken>,
    ) -> PresentationOperationResult {
        let mut result = PresentationResult::default();
        let token = expected.unwrap_or(&self.token).clone();
        if self.accept_input(session, &token, "RequestAdvance", &mut result) {
            let outcome = self.request_advance_core(session, &token, &mut result);
            return result.finish(outcome);
        }
        Ok(result)
    }

    fn bound_lane(&self, session: &Sequencer) -> Option<super::LaneId> {
        let root = &session[ROOT];
        (self.lane_id.as_ref().is_none_or(|id| id == &root.id) && session.is_active_presentation())
            .then_some(ROOT)
    }

    fn status(&self, session: &Sequencer) -> ExecutionStatus {
        self.bound_lane(session)
            .map_or(ExecutionStatus::Completed, |lane| session[lane].status)
    }

    fn payload<'a>(&self, session: &'a Sequencer) -> Option<&'a TextPayload> {
        session[self.bound_lane(session)?].payload.as_ref()
    }

    fn accept_input(
        &self,
        session: &Sequencer,
        token: &PresentationToken,
        operation: &str,
        result: &mut PresentationResult,
    ) -> bool {
        if *token == self.token && session.matches_current_presentation(token) {
            return true;
        }
        result.ignored(session, operation, token);
        false
    }

    fn printing_can_skip(&self) -> bool {
        self.can_fast_forward && self.elapsed_in_phase >= self.fast_forward_lock_duration
    }

    fn apply_beat_state(&mut self, session: &Sequencer) {
        let lane = self.bound_lane(session);
        self.token = session.token_for(lane.map_or(0, |lane| session[lane].presentation_id));
        self.primary_text = None;
        self.primary_speaker = None;
        self.pending_advance = false;
        self.has_deferred_advance = false;
        self.elapsed_in_phase = 0.0;
        self.minimum_hold_duration = 0.0;
        self.auto_advance_duration = 0.0;
        self.elapsed_for_auto_advance = 0.0;
        self.auto_advance_on_hold_end = false;
        self.auto_advance_source = AutoAdvanceSource::None;
        self.hold_duration = 0.0;
        self.can_fast_forward = true;
        self.fast_forward_lock_duration = 0.0;
        self.uses_estimated_wait = false;
        self.uses_estimated_auto = false;
        self.phase = PresentationPhase::Idle;

        let Some(payload) = self.payload(session) else {
            return;
        };
        let (text, speaker) = primary_display(payload);
        self.primary_text = Some(text.clone());
        self.primary_speaker = speaker.cloned();
        if self.status(session) != ExecutionStatus::SuspendedAtBeat {
            return;
        }
        if payload.step_type == StepType::Directive || !payload.has_display_text() {
            self.setup_hold_phase(session.script(), payload);
            return;
        }

        self.configure_hold_timing(session.script(), payload);
        self.phase = PresentationPhase::Printing;
        if let Some(tag) = find_tag(session.script(), payload, "skippable") {
            if get_ci(&tag.named_args, "enabled").is_some_and(|value| !tag_bool(value)) {
                self.can_fast_forward = false;
                self.fast_forward_lock_duration =
                    get_ci(&tag.named_args, "seconds").map_or(f64::MAX, tag_number);
            }
        }
    }

    fn finish_printing(
        &mut self,
        session: &mut Sequencer,
        token: &PresentationToken,
        result: &mut PresentationResult,
    ) -> Result<(), Box<OperationError>> {
        if self.phase != PresentationPhase::Printing {
            result.ignored(session, "duplicate printing completion", token);
            return Ok(());
        }
        self.elapsed_in_phase = 0.0;
        if let Some(payload) = self.payload(session) {
            self.setup_hold_phase(session.script(), payload);
        } else {
            self.phase = PresentationPhase::Holding;
        }

        if self.auto_advance_on_hold_end && self.hold_duration <= 0.0 {
            self.request_advance_core(session, token, result)?;
        }
        Ok(())
    }

    fn request_advance_core(
        &mut self,
        session: &mut Sequencer,
        token: &PresentationToken,
        result: &mut PresentationResult,
    ) -> Result<(), Box<OperationError>> {
        match self.phase {
            PresentationPhase::Idle | PresentationPhase::Completed => {
                result.ignored(session, "duplicate advance request", token);
                return Ok(());
            }
            PresentationPhase::Printing
                if !self.can_fast_forward
                    || self.elapsed_in_phase < self.fast_forward_lock_duration =>
            {
                return Ok(());
            }
            PresentationPhase::Holding if !self.allow_click_interrupt_hold() => return Ok(()),
            _ => {}
        }
        self.pending_advance = true;
        self.process_advances(session, result)
    }

    fn process_advances(
        &mut self,
        session: &mut Sequencer,
        result: &mut PresentationResult,
    ) -> Result<(), Box<OperationError>> {
        self.has_deferred_advance = false;
        let mut advances = 0;
        while self.status(session) == ExecutionStatus::SuspendedAtBeat
            && session.matches_current_presentation(&self.token)
            && (self.pending_advance
                || (self.phase == PresentationPhase::Holding
                    && self.auto_advance_on_hold_end
                    && self.hold_duration <= 0.0))
        {
            if advances >= self.max_auto_advances_per_batch {
                self.has_deferred_advance = true;
                result.push(
                    &self.token,
                    PresentationDeliveryKind::BatchAdvanceLimitReached(advances),
                );
                break;
            }
            self.pending_advance = false;
            self.phase = PresentationPhase::Completed;
            result.push(&self.token, PresentationDeliveryKind::AdvanceRequested);
            if !self.auto_step_sequencer {
                break;
            }

            result.turn(&self.token, session.step_with_token(&self.token)?);
            advances += 1;
            self.apply_beat_state(session);
            result.push(
                &self.token,
                PresentationDeliveryKind::BeatChanged {
                    status: session.status(),
                    presentations: session.get_active_presentations(),
                },
            );
        }
        if self.status(session) != ExecutionStatus::SuspendedAtBeat {
            self.pending_advance = false;
        }
        Ok(())
    }

    fn setup_hold_phase(&mut self, script: &Script, payload: &TextPayload) {
        self.phase = PresentationPhase::Holding;
        self.elapsed_in_phase = 0.0;
        self.elapsed_for_auto_advance = 0.0;
        self.configure_hold_timing(script, payload);
    }

    fn configure_hold_timing(&mut self, script: &Script, payload: &TextPayload) {
        let next = find_tag(script, payload, "next");
        let wait = find_tag(script, payload, "wait");
        let auto = payload.auto_policy.filter(|policy| policy.enabled);
        self.uses_estimated_wait =
            wait.is_some_and(|tag| get_ci(&tag.named_args, "seconds").is_none());
        self.uses_estimated_auto = false;
        self.minimum_hold_duration = if self.uses_estimated_wait {
            estimate_reading_time(payload)
        } else {
            wait.map_or(0.0, |tag| max(0.0, tag_seconds(tag)))
        };
        self.auto_advance_source = if next.is_some() {
            AutoAdvanceSource::Next
        } else if auto.is_some() {
            AutoAdvanceSource::AutoRegion
        } else if payload.step_type == StepType::Directive {
            AutoAdvanceSource::Directive
        } else {
            AutoAdvanceSource::None
        };
        self.auto_advance_on_hold_end = self.auto_advance_source != AutoAdvanceSource::None;
        self.auto_advance_duration = if let Some(tag) = next {
            max(0.0, tag_seconds(tag))
        } else if let Some(auto) = auto.filter(|_| wait.is_none()) {
            self.uses_estimated_auto =
                auto.use_estimated_reading_time && payload.step_type == StepType::Text;
            if self.uses_estimated_auto {
                estimate_reading_time(payload)
            } else {
                max(0.0, auto.default_wait_seconds)
            }
        } else {
            0.0
        };
        self.hold_duration = max(self.minimum_hold_duration, self.auto_advance_duration);
    }

    fn refresh_hold_timing(&mut self, payload: &TextPayload) {
        let duration = estimate_reading_time(payload);
        if self.uses_estimated_wait {
            self.elapsed_in_phase =
                rescale(self.elapsed_in_phase, self.minimum_hold_duration, duration);
            self.minimum_hold_duration = duration;
        }
        if self.uses_estimated_auto {
            self.elapsed_for_auto_advance = rescale(
                self.elapsed_for_auto_advance,
                self.auto_advance_duration,
                duration,
            );
            self.auto_advance_duration = duration;
            self.elapsed_in_phase = self.elapsed_for_auto_advance;
        }
        self.hold_duration = max(self.minimum_hold_duration, self.auto_advance_duration);
    }
}

fn primary_display(
    payload: &TextPayload,
) -> (&ResolvedLocalizedValue, Option<&ResolvedLocalizedValue>) {
    (
        &payload.text.primary,
        payload.speaker_name.as_ref().map(|name| &name.primary),
    )
}

fn estimate_reading_time(payload: &TextPayload) -> f64 {
    let text = payload.content();
    let lang = payload
        .text
        .primary
        .actual_language
        .as_deref()
        .unwrap_or_default();
    let base = primary_subtag(lang);
    let reading = if eq_ci(base, "zh")
        || eq_ci(base, "ja")
        || (lang.is_empty()
            && text
                .chars()
                .any(|c| matches!(c, '\u{4e00}'..='\u{9fff}' | '\u{3040}'..='\u{30ff}')))
    {
        max(1.0, text.encode_utf16().count() as f64 / 7.0)
    } else {
        max(
            1.0,
            text.split(' ').filter(|word| !word.is_empty()).count() as f64 / 3.5,
        )
    };
    payload
        .text
        .primary
        .segments
        .iter()
        .flatten()
        .fold(reading, |seconds, segment| match segment {
            ResolvedTextSegment::Tag(tag) => {
                seconds + crate::validator::inline_wait_seconds(tag).unwrap_or(0.0)
            }
            _ => seconds,
        })
}

fn rescale(elapsed: f64, old_duration: f64, new_duration: f64) -> f64 {
    let progress = if old_duration > 0.0 {
        let ratio = elapsed / old_duration;
        if ratio > 1.0 {
            1.0
        } else {
            ratio
        }
    } else {
        1.0
    };
    progress * new_duration
}

// Match Math.Max, including NaN propagation and signed zeros.
fn max(a: f64, b: f64) -> f64 {
    if a.is_nan() || a > b || (a == b && b.is_sign_negative()) {
        a
    } else {
        b
    }
}

fn find_tag<'a>(script: &'a Script, payload: &TextPayload, name: &str) -> Option<&'a Tag> {
    payload
        .tags
        .iter()
        .map(|&id| &script[id])
        .find(|tag| eq_ci(&tag.name, name))
}

fn tag_seconds(tag: &Tag) -> f64 {
    get_ci(&tag.named_args, "seconds").map_or(0.0, tag_number)
}

fn tag_number(value: &TagValue) -> f64 {
    match value {
        TagValue::Bool(value) => f64::from(*value),
        TagValue::String(value) => parse_f64(value)
            .or_else(|| {
                // Invariant Convert.ToDouble also accepts grouping in the integer part.
                let comma = value.find(',')?;
                let split = value.find(['.', 'e', 'E']).unwrap_or(value.len());
                (comma < split
                    && value[..comma].bytes().any(|b| b.is_ascii_digit())
                    && !value[split..].contains(','))
                .then(|| value.replace(',', ""))
                .and_then(|ungrouped| parse_f64(&ungrouped))
            })
            .unwrap_or_default(),
        _ => value.number().unwrap_or_default(),
    }
}

fn tag_bool(value: &TagValue) -> bool {
    match value {
        TagValue::Bool(value) => *value,
        TagValue::String(value) => eq_ci(
            value.trim_matches(|c: char| c == '\0' || c.is_whitespace()),
            "true",
        ),
        _ => value.number().is_some_and(|value| value != 0.0),
    }
}

fn validate_delta(delta: f64) -> Result<(), Box<PresentationError>> {
    if !delta.is_finite() || delta < 0.0 {
        Err(PresentationError::invalid_argument("deltaTime"))
    } else {
        Ok(())
    }
}

/// Lifetime of a displayed statement, independent of printing and advancing the story.
#[derive(Debug, Default)]
pub struct DisplayLifetimeController {
    token: PresentationToken,
    duration_seconds: Option<f64>,
    elapsed_seconds: f64,
    is_counting: bool,
    is_hidden: bool,
}

impl DisplayLifetimeController {
    pub fn token(&self) -> &PresentationToken {
        &self.token
    }

    pub fn duration_seconds(&self) -> Option<f64> {
        self.duration_seconds
    }

    pub fn elapsed_seconds(&self) -> f64 {
        self.elapsed_seconds
    }

    pub fn is_counting(&self) -> bool {
        self.is_counting
    }

    pub fn is_hidden(&self) -> bool {
        self.is_hidden
    }

    pub fn show(
        &mut self,
        script: &Script,
        payload: &TextPayload,
        token: &PresentationToken,
    ) -> PresentationResult {
        self.token = token.clone();
        self.duration_seconds = payload
            .tags
            .iter()
            .map(|&id| &script[id])
            .rfind(|tag| eq_ci(&tag.name, "duration"))
            .map(tag_seconds);
        self.elapsed_seconds = 0.0;
        self.is_counting = false;
        self.is_hidden = false;
        if payload.step_type == StepType::Directive || !payload.has_display_text() {
            return self.notify_printing_finished(token);
        }
        PresentationResult::default()
    }

    pub fn notify_printing_finished(&mut self, token: &PresentationToken) -> PresentationResult {
        if *token == self.token
            && !self.is_counting
            && !self.is_hidden
            && self.duration_seconds.is_some()
        {
            self.is_counting = true;
            return self.tick(0.0);
        }
        PresentationResult::default()
    }

    pub fn update(&mut self, delta: f64) -> PresentationOperationResult {
        validate_delta(delta)?;
        Ok(self.tick(delta))
    }

    fn tick(&mut self, delta: f64) -> PresentationResult {
        let mut result = PresentationResult::default();
        if let Some(duration) = self
            .duration_seconds
            .filter(|_| self.is_counting && !self.is_hidden)
        {
            self.elapsed_seconds += delta;
            if self.elapsed_seconds < duration {
                return result;
            }
            self.is_hidden = true;
            self.is_counting = false;
            result.push(&self.token, PresentationDeliveryKind::HideRequested);
        }
        result
    }

    pub fn clear(&mut self) -> PresentationResult {
        self.is_counting = false;
        self.duration_seconds = None;
        self.token = PresentationToken::default();
        PresentationResult::default()
    }
}
