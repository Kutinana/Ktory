use std::collections::HashMap;

use super::{
    ExecutionStatus, LaneId, OperationResult, PresentationToken, RuntimeError, Sequencer,
    StoryOutputKind, TurnResult, ROOT,
};
use crate::ast::{
    get_ci, AutoId, BlockId, ItemId, Script, SpeakerId, StepId, StepKind, Tag, TagId, TextSegment,
};
use crate::locale::{locale_candidates, normalize_locale};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StepType {
    Text,
    Directive,
}

/// The renderer-facing settings of a lexically scoped automatic playback policy.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AutoPolicyData {
    pub enabled: bool,
    pub use_estimated_reading_time: bool,
    pub default_wait_seconds: f64,
}

#[derive(Clone, Copy)]
pub(super) struct RuntimeAutoPolicy {
    #[cfg(feature = "snapshots")]
    pub(super) scope: Option<BlockId>,
    pub(super) data: AutoPolicyData,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ResolvedLocalizedValue {
    pub content: String,
    pub segments: Option<Vec<ResolvedTextSegment>>,
    pub requested_language: Option<String>,
    pub actual_language: Option<String>,
}

/// An inline segment with tag arguments resolved from the script arena.
#[derive(Debug, Clone, PartialEq)]
pub enum ResolvedTextSegment {
    Text { content: String, is_literal: bool },
    Tag(Tag),
    EndTag { name: String },
}

fn resolve_segments(script: &Script, pieces: &[TextSegment]) -> Vec<ResolvedTextSegment> {
    pieces
        .iter()
        .map(|piece| match piece {
            TextSegment::Text {
                content,
                is_literal,
            } => ResolvedTextSegment::Text {
                content: content.clone(),
                is_literal: *is_literal,
            },
            TextSegment::Tag(id) => ResolvedTextSegment::Tag(script[*id].clone()),
            TextSegment::EndTag { name } => ResolvedTextSegment::EndTag { name: name.clone() },
        })
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LocalizedTextOutput {
    pub primary: ResolvedLocalizedValue,
    pub secondary: Option<ResolvedLocalizedValue>,
}

#[derive(Debug, Clone)]
pub struct TextPayload {
    #[cfg(feature = "multi-file-projects")]
    pub file_path: Option<String>,
    pub step_id: String,
    pub presentation_id: i64,
    pub step_type: StepType,
    pub line_number: u32,
    pub text: LocalizedTextOutput,
    pub speaker_name: Option<LocalizedTextOutput>,
    pub speaker_id: Option<String>,
    pub tags: Vec<TagId>,
    pub auto_policy: Option<AutoPolicyData>,
}

impl TextPayload {
    pub fn content(&self) -> &str {
        &self.text.primary.content
    }

    pub fn has_display_text(&self) -> bool {
        !self.content().is_empty()
            || self.text.primary.segments.as_ref().is_some_and(|pieces| {
                pieces
                    .iter()
                    .any(|part| matches!(part, ResolvedTextSegment::Tag(tag) if tag.name == "wait"))
            })
    }

    pub fn is_narration(&self) -> bool {
        self.speaker_name
            .as_ref()
            .is_none_or(|name| name.primary.content.is_empty())
    }

    pub fn is_auto(&self) -> bool {
        self.auto_policy.is_some_and(|policy| policy.enabled)
    }
}

#[derive(Debug, Clone)]
pub struct ChoiceOption {
    #[cfg(feature = "multi-file-projects")]
    pub file_path: Option<String>,
    pub id: String,
    pub line_number: u32,
    pub text: LocalizedTextOutput,
    pub marker: char,
    pub is_consumed: bool,
    pub can_select: bool,
    pub tags: Vec<TagId>,
}

impl ChoiceOption {
    pub fn label(&self) -> &str {
        &self.text.primary.content
    }
}

#[derive(Debug, Clone)]
pub struct ChoicePayload {
    #[cfg(feature = "multi-file-projects")]
    pub file_path: Option<String>,
    pub presentation_id: i64,
    pub line_number: u32,
    pub container_name: String,
    pub is_loop: bool,
    pub tags: Vec<TagId>,
    pub options: Vec<ChoiceOption>,
}

impl ChoicePayload {
    pub fn selectable_count(&self) -> usize {
        self.options
            .iter()
            .filter(|option| option.can_select)
            .count()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LanguageRefreshChange {
    Unchanged,
    SecondaryOnly,
    PrimaryChanged,
}

impl LocalizedTextOutput {
    fn change(previous: Option<&Self>, current: Option<&Self>) -> LanguageRefreshChange {
        if !same_display(
            previous.map(|value| &value.primary),
            current.map(|value| &value.primary),
        ) {
            LanguageRefreshChange::PrimaryChanged
        } else if !same_display(
            previous.and_then(|value| value.secondary.as_ref()),
            current.and_then(|value| value.secondary.as_ref()),
        ) {
            LanguageRefreshChange::SecondaryOnly
        } else {
            LanguageRefreshChange::Unchanged
        }
    }
}

pub(super) fn same_display(
    first: Option<&ResolvedLocalizedValue>,
    second: Option<&ResolvedLocalizedValue>,
) -> bool {
    match (first, second) {
        (None, None) => true,
        (Some(first), Some(second)) => {
            first.content == second.content
                && same_locale(
                    first.actual_language.as_deref(),
                    second.actual_language.as_deref(),
                )
                && first.segments == second.segments
        }
        _ => false,
    }
}

fn same_locale(first: Option<&str>, second: Option<&str>) -> bool {
    match (first, second) {
        (None, None) => true,
        (Some(first), Some(second)) => {
            first.len() == second.len()
                && first.bytes().zip(second.bytes()).all(|(left, right)| {
                    left.eq_ignore_ascii_case(&right)
                        || matches!((left, right), (b'_', b'-') | (b'-', b'_'))
                })
        }
        _ => false,
    }
}

fn language_preference(locale: Option<&str>) -> Option<&str> {
    locale.map(str::trim).filter(|locale| !locale.is_empty())
}

struct SectionOverride {
    section: BlockId,
    primary: String,
    secondary: Option<String>,
}

pub(super) struct LanguageState {
    speakers: HashMap<String, SpeakerId>,
    requested_locale: Option<String>,
    secondary_language: Option<String>,
    section_overrides: Vec<SectionOverride>,
}

impl LanguageState {
    pub(super) fn new(script: &Script) -> Self {
        Self {
            speakers: script.speaker_alias_map(),
            requested_locale: None,
            secondary_language: None,
            section_overrides: Vec::new(),
        }
    }

    pub(super) fn reset(&mut self, primary: Option<&str>, secondary: Option<&str>) {
        self.set(language_preference(primary), language_preference(secondary));
        self.section_overrides.clear();
    }

    fn set(&mut self, primary: Option<&str>, secondary: Option<&str>) {
        self.requested_locale = primary.map(normalize_locale);
        self.secondary_language = secondary.map(normalize_locale);
    }
}

struct Languages<'a> {
    primary: Option<&'a str>,
    secondary: Option<&'a str>,
    baseline: Option<&'a str>,
}

impl Languages<'_> {
    fn fallback_message(
        &self,
        subject: impl std::fmt::Display,
        by_order: bool,
        actual: Option<&str>,
    ) -> Option<String> {
        if !by_order {
            return None;
        }
        // With no requested or declared language, source order is a normal choice.
        let requested = self.primary?;
        let actual = actual?;
        let baseline = self.baseline.map_or_else(String::new, |locale| {
            format!(" or default language '{locale}'")
        });
        Some(format!(
            "{subject} has no translation for requested language '{requested}'{baseline}; using available language '{actual}'."
        ))
    }
}

impl Sequencer {
    /// Refresh one dialogue group's wording at the current playhead. A change
    /// to executable structure requires the caller to start the new script.
    pub fn refresh_dialogue(&mut self, updated: crate::Script) -> Option<TurnResult> {
        if matches!(
            self.status(),
            ExecutionStatus::Completed | ExecutionStatus::Error
        ) || !self.script.same_dialogue_layout(&updated)
        {
            return None;
        }
        self.script = updated;
        #[cfg(feature = "snapshots")]
        {
            self.snapshot_metadata = Default::default();
        }
        self.bump_language();
        let mut turn = TurnResult::default();
        self.refresh_all_language_outputs(&mut turn);
        Some(turn)
    }
    /// Session summary only. Each output resolves its own source section's baseline.
    pub fn requested_language(&self) -> Option<&str> {
        self.language
            .requested_locale
            .as_deref()
            .or_else(|| self.default_language())
    }

    pub fn default_language(&self) -> Option<&str> {
        self.script.default_lang.as_deref()
    }

    pub fn secondary_language(&self) -> Option<&str> {
        self.language.secondary_language.as_deref()
    }

    pub fn set_language(&mut self, requested_locale: Option<&str>) -> OperationResult {
        let secondary = self.language.secondary_language.clone();
        self.set_language_output(requested_locale, secondary.as_deref())
    }

    pub fn set_language_with_token(
        &mut self,
        requested_locale: Option<&str>,
        token: &PresentationToken,
    ) -> OperationResult {
        self.with_language_token("SetLanguage", token, |session| {
            session.set_language(requested_locale)
        })
    }

    pub fn set_secondary_language(&mut self, requested_locale: Option<&str>) -> OperationResult {
        let primary = self.language.requested_locale.clone();
        self.set_language_output(primary.as_deref(), requested_locale)
    }

    pub fn set_secondary_language_with_token(
        &mut self,
        requested_locale: Option<&str>,
        token: &PresentationToken,
    ) -> OperationResult {
        self.with_language_token("SetSecondaryLanguage", token, |session| {
            session.set_secondary_language(requested_locale)
        })
    }

    pub fn set_language_output(
        &mut self,
        primary: Option<&str>,
        secondary: Option<&str>,
    ) -> OperationResult {
        self.collect_turn(|session, turn| {
            let primary = language_preference(primary);
            let secondary = language_preference(secondary);
            let language = &mut session.language;
            if !same_locale(language.requested_locale.as_deref(), primary)
                || !same_locale(language.secondary_language.as_deref(), secondary)
            {
                language.set(primary, secondary);
                session.bump_language();
                session.refresh_all_language_outputs(turn);
            }
            Ok(())
        })
    }

    pub fn set_language_output_with_token(
        &mut self,
        primary: Option<&str>,
        secondary: Option<&str>,
        token: &PresentationToken,
    ) -> OperationResult {
        self.with_language_token("SetLanguageOutput", token, |session| {
            session.set_language_output(primary, secondary)
        })
    }

    pub fn set_section_language_output(
        &mut self,
        section: &str,
        primary: &str,
        secondary: Option<&str>,
    ) -> OperationResult {
        self.collect_turn(|session, turn| {
            let section = session.language_section(section)?;
            if primary.trim().is_empty() {
                return Err(RuntimeError::argument(
                    "primaryLocale",
                    "A primary locale is required.",
                ));
            }
            let secondary = language_preference(secondary);
            let overrides = &mut session.language.section_overrides;
            let existing = overrides.iter_mut().find(|entry| entry.section == section);
            if let Some(entry) = existing {
                if same_locale(Some(&entry.primary), Some(primary))
                    && same_locale(entry.secondary.as_deref(), secondary)
                {
                    return Ok(());
                }
                entry.primary = normalize_locale(primary);
                entry.secondary = secondary.map(normalize_locale);
            } else {
                overrides.push(SectionOverride {
                    section,
                    primary: normalize_locale(primary),
                    secondary: secondary.map(normalize_locale),
                });
            }
            session.refresh_all_language_outputs(turn);
            Ok(())
        })
    }

    pub fn set_section_language_output_with_token(
        &mut self,
        section: &str,
        primary: &str,
        secondary: Option<&str>,
        token: &PresentationToken,
    ) -> OperationResult {
        self.with_language_token("SetSectionLanguageOutput", token, |session| {
            session.set_section_language_output(section, primary, secondary)
        })
    }

    pub fn clear_section_language_output(&mut self, section: &str) -> OperationResult {
        self.collect_turn(|session, turn| {
            let section = session.language_section(section)?;
            let overrides = &mut session.language.section_overrides;
            if let Some(index) = overrides.iter().position(|entry| entry.section == section) {
                overrides.remove(index);
                session.refresh_all_language_outputs(turn);
            }
            Ok(())
        })
    }

    pub fn clear_section_language_output_with_token(
        &mut self,
        section: &str,
        token: &PresentationToken,
    ) -> OperationResult {
        self.with_language_token("ClearSectionLanguageOutput", token, |session| {
            session.clear_section_language_output(section)
        })
    }

    fn with_language_token(
        &mut self,
        operation: &str,
        token: &PresentationToken,
        action: impl FnOnce(&mut Self) -> OperationResult,
    ) -> OperationResult {
        if self.accept_language_input(token) {
            action(self)
        } else {
            self.collect_turn(|session, turn| {
                session.ignore_input(turn, operation, token);
                Ok(())
            })
        }
    }

    fn language_section(&self, section: &str) -> Result<BlockId, RuntimeError> {
        self.find_section(section, None).ok_or_else(|| {
            RuntimeError::argument("section", format!("Section '{section}' was not found."))
        })
    }

    fn language_output(&self, section: Option<BlockId>) -> Languages<'_> {
        let settings = section.map(|section| &self.script[section].languages);
        let baseline = settings
            .and_then(|settings| settings.default_language.as_deref())
            .or_else(|| {
                if self.script.project_layout().is_none() {
                    self.default_language()
                } else {
                    None
                }
            });
        if let Some(entry) = section.and_then(|section| {
            self.language
                .section_overrides
                .iter()
                .find(|entry| entry.section == section)
        }) {
            return Languages {
                primary: Some(&entry.primary),
                secondary: entry.secondary.as_deref(),
                baseline,
            };
        }

        let requested = self.language.requested_locale.as_deref();
        let fixed_primary = settings.and_then(|settings| settings.primary_language.as_deref());
        let primary = fixed_primary.or(requested).or(baseline);
        let global_secondary = self.secondary_language();
        let secondary = if let Some(fixed_secondary) =
            settings.and_then(|settings| settings.secondary_language.as_deref())
        {
            (fixed_secondary != "off").then_some(fixed_secondary)
        } else if let Some(fixed) = fixed_primary {
            requested
                .filter(|requested| *requested != fixed)
                .or_else(|| global_secondary.filter(|secondary| *secondary != fixed))
        } else {
            global_secondary
        };
        Languages {
            primary,
            secondary,
            baseline,
        }
    }

    pub(super) fn lexical_auto_policy(&self, id: Option<AutoId>) -> Option<RuntimeAutoPolicy> {
        id.map(|id| {
            let policy = &self.script[id];
            RuntimeAutoPolicy {
                #[cfg(feature = "snapshots")]
                scope: Some(policy.scope_block),
                data: AutoPolicyData {
                    enabled: true,
                    use_estimated_reading_time: policy.use_estimated_reading_time,
                    default_wait_seconds: policy.default_wait_seconds,
                },
            }
        })
    }

    pub(super) fn create_beat_payload(
        &mut self,
        lane: LaneId,
        step_id: StepId,
        presentation_id: i64,
        auto_policy: Option<RuntimeAutoPolicy>,
        turn: &mut TurnResult,
    ) -> TextPayload {
        let (payload, warnings) = self.build_beat_payload(
            step_id,
            presentation_id,
            auto_policy.map(|policy| policy.data),
        );
        for warning in warnings.into_iter().flatten() {
            self.warn_fallback_once(lane, turn, warning, payload.line_number);
        }
        payload
    }

    pub(super) fn build_beat_payload(
        &self,
        step_id: StepId,
        presentation_id: i64,
        auto_policy: Option<AutoPolicyData>,
    ) -> (TextPayload, [Option<String>; 2]) {
        let step = &self.script[step_id];
        let mut payload = TextPayload {
            #[cfg(feature = "multi-file-projects")]
            file_path: self.script.step_file_path(step_id).map(str::to_owned),
            step_id: format!("{}:{presentation_id}", self.current_session_id()),
            presentation_id,
            step_type: StepType::Text,
            line_number: step.line_number,
            text: LocalizedTextOutput::default(),
            speaker_name: None,
            speaker_id: None,
            tags: step.tags.clone(),
            auto_policy,
        };
        let warnings = match &step.kind {
            StepKind::Text { .. } => self.resolve_text_payload(step_id, &mut payload).2,
            StepKind::Directive { name } => {
                payload.step_type = StepType::Directive;
                payload.text.primary = ResolvedLocalizedValue {
                    content: name.clone(),
                    actual_language: self.requested_language().map(str::to_owned),
                    requested_language: self.requested_language().map(str::to_owned),
                    segments: None,
                };
                [None, None]
            }
            _ => unreachable!("a beat is a text or directive step"),
        };
        (payload, warnings)
    }

    pub(super) fn create_choice_option(
        &mut self,
        lane: LaneId,
        item: ItemId,
        is_consumed: bool,
        can_select: bool,
        turn: &mut TurnResult,
    ) -> ChoiceOption {
        let (option, warning) = self.build_choice_option(item, is_consumed, can_select);
        if let Some(warning) = warning {
            self.warn_fallback_once(lane, turn, warning, option.line_number);
        }
        option
    }

    pub(super) fn build_choice_option(
        &self,
        item: ItemId,
        is_consumed: bool,
        can_select: bool,
    ) -> (ChoiceOption, Option<String>) {
        let data = &self.script[item];
        let mut option = ChoiceOption {
            #[cfg(feature = "multi-file-projects")]
            file_path: data
                .section
                .and_then(|block| self.script.block_file_path(block))
                .map(str::to_owned),
            id: data.id.clone(),
            line_number: data.line_number,
            text: LocalizedTextOutput::default(),
            marker: data.marker,
            is_consumed,
            can_select,
            tags: data.tags.clone(),
        };
        let (_, _, warning) = self.resolve_choice_option(item, &mut option);
        (option, warning)
    }

    fn refresh_text_payload(
        &mut self,
        lane: LaneId,
        step_id: StepId,
        payload: &mut TextPayload,
        turn: &mut TurnResult,
    ) -> (LanguageRefreshChange, bool) {
        let (change, modified, warnings) = self.resolve_text_payload(step_id, payload);
        for warning in warnings.into_iter().flatten() {
            self.warn_fallback_once(lane, turn, warning, self.script[step_id].line_number);
        }
        (change, modified)
    }

    fn resolve_text_payload(
        &self,
        step_id: StepId,
        payload: &mut TextPayload,
    ) -> (LanguageRefreshChange, bool, [Option<String>; 2]) {
        let step = &self.script[step_id];
        let StepKind::Text {
            speaker,
            speaker_segments,
            text_variants,
            text_variant_segments,
            section,
        } = &step.kind
        else {
            unreachable!("only text has localized variants");
        };
        let locales = self.language_output(*section);
        let (text, text_fallback) = resolve_output(
            &self.script,
            text_variants,
            text_variant_segments,
            &locales,
            None,
        );
        let text_warning = locales.fallback_message(
            "Text",
            text_fallback,
            text.primary.actual_language.as_deref(),
        );
        let mut speaker_warning = None;
        let mut speaker_id = speaker.clone();
        let speaker_name = speaker
            .as_ref()
            .filter(|name| !name.is_empty())
            .map(|name| {
                let id = match self.script.project_layout() {
                    Some(project) => section.and_then(|block| project.speaker(block, name)),
                    None => self.language.speakers.get(name.as_str()).copied(),
                };
                if let Some(id) = id {
                    let speaker = &self.script[id];
                    let file_default = match self.script.project_layout() {
                        Some(project) => section.and_then(|block| {
                            self.script[project.root(block)]
                                .languages
                                .default_language
                                .as_deref()
                        }),
                        None => self.default_language(),
                    };
                    let inherited = file_default
                        .filter(|default| !same_locale(locales.baseline, Some(default)));
                    let (mut output, fallback) = resolve_output(
                        &self.script,
                        &speaker.display_names,
                        &speaker.display_name_segments,
                        &locales,
                        inherited,
                    );
                    if output.primary.content.is_empty() {
                        output.primary.content = speaker.id.clone().unwrap_or_default();
                        output.primary.actual_language = None;
                    }
                    speaker_id = speaker.id.clone().or(speaker_id.take());
                    speaker_warning = locales.fallback_message(
                        format_args!(
                            "Speaker '{name}' (declared at line {})",
                            speaker.line_number
                        ),
                        fallback,
                        output.primary.actual_language.as_deref(),
                    );
                    output
                } else {
                    LocalizedTextOutput {
                        primary: ResolvedLocalizedValue {
                            content: name.clone(),
                            segments: (!speaker_segments.is_empty())
                                .then(|| resolve_segments(&self.script, speaker_segments)),
                            requested_language: locales.primary.map(str::to_owned),
                            ..ResolvedLocalizedValue::default()
                        },
                        secondary: None,
                    }
                }
            });
        let change = LocalizedTextOutput::change(Some(&payload.text), Some(&text)).max(
            LocalizedTextOutput::change(payload.speaker_name.as_ref(), speaker_name.as_ref()),
        );
        let modified = payload.text != text
            || payload.speaker_name != speaker_name
            || payload.speaker_id != speaker_id;
        payload.text = text;
        payload.speaker_name = speaker_name;
        payload.speaker_id = speaker_id;
        (change, modified, [text_warning, speaker_warning])
    }

    fn refresh_choice_option(
        &mut self,
        lane: LaneId,
        item_id: ItemId,
        option: &mut ChoiceOption,
        turn: &mut TurnResult,
    ) -> (LanguageRefreshChange, bool) {
        let (change, modified, warning) = self.resolve_choice_option(item_id, option);
        if let Some(warning) = warning {
            self.warn_fallback_once(lane, turn, warning, self.script[item_id].line_number);
        }
        (change, modified)
    }

    fn resolve_choice_option(
        &self,
        item_id: ItemId,
        option: &mut ChoiceOption,
    ) -> (LanguageRefreshChange, bool, Option<String>) {
        let item = &self.script[item_id];
        let locales = self.language_output(item.section);
        let (output, fallback) = resolve_output(
            &self.script,
            &item.label_variants,
            &item.label_variant_segments,
            &locales,
            None,
        );
        let warning = locales.fallback_message(
            "Choice label",
            fallback,
            output.primary.actual_language.as_deref(),
        );
        let change = LocalizedTextOutput::change(Some(&option.text), Some(&output));
        let modified = option.text != output;
        option.text = output;
        (change, modified, warning)
    }

    fn refresh_all_language_outputs(&mut self, turn: &mut TurnResult) {
        let mut retained = std::mem::take(&mut self.retained);
        let mut refreshed_main_payload = false;
        for (slot, entry) in retained.iter_mut().enumerate() {
            let Some(entry) = entry else { continue };
            self.mark_retained_slot(slot);
            let active = entry.payload.is_none();
            let mut payload = entry.payload.take().unwrap_or_else(|| {
                self[entry.lane]
                    .payload
                    .take()
                    .expect("retained active payload")
            });
            let (change, modified) =
                self.refresh_text_payload(entry.lane, entry.step, &mut payload, turn);
            self.publish_output(
                StoryOutputKind::LanguageRefresh,
                entry.lane,
                Some(payload.clone()),
                None,
                change,
                turn,
            );
            if active {
                self[entry.lane].payload = Some(payload);
                if entry.lane == ROOT && modified {
                    self.bump_payload();
                }
                refreshed_main_payload |= entry.lane == ROOT;
            } else {
                entry.payload = Some(payload);
            }
        }
        self.retained = retained;

        let Some(step) = self[ROOT].flow.step else {
            return;
        };
        match self[ROOT].status {
            ExecutionStatus::AwaitingChoice => {
                let StepKind::Container { .. } = &self.script[step].kind else {
                    return;
                };
                let Some(mut choice) = self[ROOT].choice.take() else {
                    return;
                };
                let mut change = LanguageRefreshChange::Unchanged;
                let mut choice_modified = false;
                // Refresh the labels while preserving each option's evaluated guard.
                for (index, option) in choice.options.iter_mut().enumerate() {
                    let item = self.script[step].container_items()[index];
                    let (option_change, option_modified) =
                        self.refresh_choice_option(ROOT, item, option, turn);
                    change = change.max(option_change);
                    choice_modified |= option_modified;
                }
                self[ROOT].choice = Some(choice.clone());
                if choice_modified {
                    self.bump_choice();
                }
                self.publish_output(
                    StoryOutputKind::LanguageRefresh,
                    ROOT,
                    None,
                    Some(choice),
                    change,
                    turn,
                );
            }
            ExecutionStatus::SuspendedAtBeat
                if !refreshed_main_payload
                    && matches!(self.script[step].kind, StepKind::Text { .. }) =>
            {
                let Some(mut payload) = self[ROOT].payload.take() else {
                    return;
                };
                let (change, modified) = self.refresh_text_payload(ROOT, step, &mut payload, turn);
                let token = self.current_presentation_token();
                // A released beat keeps its input token and its refreshed internal payload.
                if payload.content().is_empty()
                    && self.released_main_output.as_ref() != Some(&token)
                {
                    self.publish_output(
                        StoryOutputKind::LanguageRefresh,
                        ROOT,
                        Some(payload.clone()),
                        None,
                        change,
                        turn,
                    );
                }
                self[ROOT].payload = Some(payload);
                if modified {
                    self.bump_payload();
                }
            }
            _ => {}
        }
    }
}

fn resolve_output(
    script: &Script,
    variants: &[(String, String)],
    segments: &[(String, Vec<TextSegment>)],
    languages: &Languages<'_>,
    inherited: Option<&str>,
) -> (LocalizedTextOutput, bool) {
    let (content, key, actual, fallback) = select_primary(variants, segments, languages, inherited);
    let primary = ResolvedLocalizedValue {
        content: content.into(),
        segments: key
            .and_then(|key| get_ci(segments, key))
            .map(|pieces| resolve_segments(script, pieces)),
        requested_language: languages.primary.map(str::to_owned),
        actual_language: actual.map(str::to_owned),
    };
    let secondary = languages.secondary.and_then(|secondary| {
        let (content, key, selected) = locale_candidates(secondary).find_map(|candidate| {
            if let Some(content) = nonempty_variant(variants, segments, candidate) {
                Some((content, candidate, candidate))
            } else if same_locale(Some(candidate), languages.baseline) {
                Some((nonempty_variant(variants, segments, "")?, "", candidate))
            } else {
                None
            }
        })?;
        if same_locale(Some(selected), actual) {
            return None;
        }
        Some(ResolvedLocalizedValue {
            content: content.into(),
            segments: get_ci(segments, key).map(|pieces| resolve_segments(script, pieces)),
            requested_language: Some(secondary.into()),
            actual_language: Some(selected.into()),
        })
    });
    (LocalizedTextOutput { primary, secondary }, fallback)
}

fn nonempty_variant<'a>(
    variants: &'a [(String, String)],
    segments: &[(String, Vec<TextSegment>)],
    key: &str,
) -> Option<&'a str> {
    get_ci(variants, key)
        .filter(|content| !content.is_empty() || has_inline_tags(segments, key))
        .map(String::as_str)
}

fn has_inline_tags(segments: &[(String, Vec<TextSegment>)], key: &str) -> bool {
    get_ci(segments, key).is_some_and(|pieces| {
        pieces
            .iter()
            .any(|piece| matches!(piece, TextSegment::Tag(_)))
    })
}

fn select_primary<'a>(
    variants: &'a [(String, String)],
    segments: &[(String, Vec<TextSegment>)],
    languages: &Languages<'a>,
    inherited: Option<&'a str>,
) -> (&'a str, Option<&'a str>, Option<&'a str>, bool) {
    for key in languages
        .primary
        .into_iter()
        .flat_map(locale_candidates)
        .chain([languages.baseline, inherited].into_iter().flatten())
        .filter(|key| !key.is_empty())
    {
        if let Some(content) = nonempty_variant(variants, segments, key) {
            return (content, Some(key), Some(key), false);
        }
    }
    if let Some(content) = nonempty_variant(variants, segments, "") {
        return (
            content,
            Some(""),
            languages.baseline.filter(|baseline| !baseline.is_empty()),
            false,
        );
    }
    if let Some((key, content)) = variants.iter().find(|(key, content)| {
        !key.is_empty() && (!content.is_empty() || has_inline_tags(segments, key))
    }) {
        return (content, Some(key), Some(key), true);
    }
    ("", None, languages.baseline, false)
}
