//! Shared JSON projections of Ktory runtime values for host bindings.

mod changes;
mod deliveries;
pub use deliveries::delivery_groups_rev;
#[cfg(feature = "stage")]
pub mod stage;
use changes::push_field;
pub use changes::StateChanges;

use ktory_core::{
    ast::{Tag, TagId, TagValue},
    dotnet::format_f64,
    json::Json,
    runtime::{
        AutoPolicyData, ChoiceOption, ChoicePayload, ClockResetRequest, ClockSnapshot,
        EvaluationRequest, ExecutionStatus, ExecutionTrace, LaneClockGate, LanePresentation,
        LanePresentationMetadata, LaneTagDispatch, LocalizedTextOutput, PresentationToken,
        ResolvedLocalizedValue, ResolvedTextSegment, StoryOutput, TextPayload,
    },
    Script,
};
use std::cell::Cell;

pub fn array<T>(values: &[T], map: impl FnMut(&T) -> Json) -> Json {
    Json::Array(values.iter().map(map).collect())
}

pub fn optional<T>(value: Option<T>, map: impl FnOnce(T) -> Json) -> Json {
    value.map_or(Json::Null, map)
}

fn number(value: f64) -> Json {
    Json::Number(format_f64(value))
}

pub fn status_name(status: ExecutionStatus) -> &'static str {
    match status {
        ExecutionStatus::Ready => "Ready",
        ExecutionStatus::SuspendedAtBeat => "SuspendedAtBeat",
        ExecutionStatus::AwaitingChoice => "AwaitingChoice",
        ExecutionStatus::Completed => "Completed",
        ExecutionStatus::Error => "Error",
        ExecutionStatus::WaitingForClock => "WaitingForClock",
        ExecutionStatus::WaitingForTrack => "WaitingForTrack",
        ExecutionStatus::WaitingForEvaluation => "WaitingForEvaluation",
    }
}

// SerializeState stringifies the top-level status explicitly. Nested enums use
// System.Text.Json's default numeric encoding, including gaps in ExecutionStatus.
fn status_number(status: ExecutionStatus) -> u32 {
    match status {
        ExecutionStatus::Ready => 0,
        ExecutionStatus::SuspendedAtBeat => 1,
        ExecutionStatus::AwaitingChoice => 2,
        ExecutionStatus::Completed => 3,
        ExecutionStatus::Error => 4,
        ExecutionStatus::WaitingForClock => 7,
        ExecutionStatus::WaitingForTrack => 8,
        ExecutionStatus::WaitingForEvaluation => 9,
    }
}

pub fn token(value: &PresentationToken) -> Json {
    Json::object([
        ("sessionId", value.session_id().into()),
        ("presentationId", value.presentation_id.into()),
    ])
}

pub fn auto_policy(value: AutoPolicyData) -> Json {
    Json::object([
        ("enabled", value.enabled.into()),
        (
            "useEstimatedReadingTime",
            value.use_estimated_reading_time.into(),
        ),
        ("defaultWaitSeconds", number(value.default_wait_seconds)),
    ])
}

macro_rules! located {
    ($json:expr, $path:expr $(,)?) => {{
        let json = $json;
        #[cfg(feature = "multi-file-projects")]
        let json = located(json, $path);
        json
    }};
}

#[cfg(feature = "multi-file-projects")]
fn located(mut json: Json, file_path: Option<&str>) -> Json {
    if let (Some(path), Json::Object(fields)) = (file_path, &mut json) {
        fields.push(("filePath".into(), path.into()));
    }
    json
}

pub fn clock_reset(value: &ClockResetRequest) -> Json {
    Json::object([
        ("sessionId", value.session_id.as_str().into()),
        ("sourceName", value.source_name.as_str().into()),
        ("clockId", value.clock_id.into()),
        ("lineNumber", value.line_number.into()),
    ])
}

pub fn evaluation(value: &EvaluationRequest) -> Json {
    Json::object([
        ("requestId", value.request_id.into()),
        ("sessionId", value.session_id.as_str().into()),
        ("expression", value.expression.as_str().into()),
        ("lineNumber", value.line_number.into()),
        ("columnNumber", value.column_number.into()),
    ])
}

pub fn clock_gate(value: &LaneClockGate) -> Json {
    Json::object([
        ("laneId", value.lane_id.as_str().into()),
        ("laneName", value.lane_name.as_str().into()),
        ("token", token(&value.token)),
        (
            "clockName",
            optional(value.clock_name.as_deref(), Json::from),
        ),
        ("clockId", value.clock_id.into()),
        (
            "sourceName",
            optional(value.source_name.as_deref(), Json::from),
        ),
        ("clockPosition", optional(value.clock_position, number)),
        ("position", number(value.position)),
        ("lineNumber", value.line_number.into()),
    ])
}

pub fn clock(value: &ClockSnapshot) -> Json {
    Json::object([
        ("clockId", value.clock_id.into()),
        ("name", optional(value.name.as_deref(), Json::from)),
        (
            "sourceName",
            optional(value.source_name.as_deref(), Json::from),
        ),
        ("ownerLaneId", value.owner_lane_id.as_str().into()),
        ("isExternal", value.is_external.into()),
        ("position", optional(value.position, number)),
        (
            "declaredAtElapsedSeconds",
            number(value.declared_at_elapsed_seconds),
        ),
        ("lineNumber", value.line_number.into()),
    ])
}

pub fn diagnostic(value: &ExecutionTrace) -> Json {
    located!(
        Json::object([
            ("kind", (1_i32 << value.kind as u32).into()),
            ("block", value.block.as_str().into()),
            ("lineNumber", value.line_number.into()),
            ("message", value.message.as_str().into()),
            ("laneId", value.lane_id.as_str().into()),
            ("laneName", value.lane_name.as_str().into()),
        ]),
        value.file_path.as_deref(),
    )
}

pub struct StateJson<'a> {
    script: &'a Script,
    non_finite_tag: Cell<bool>,
}

impl<'a> StateJson<'a> {
    pub fn new(script: &'a Script) -> Self {
        Self {
            script,
            non_finite_tag: Cell::new(false),
        }
    }

    pub fn finish(self, state: Json) -> Result<Json, String> {
        if self.non_finite_tag.get() {
            return Err(".NET number values such as positive and negative infinity cannot be written as valid JSON. To make it work when using 'JsonSerializer', consider specifying 'JsonNumberHandling.AllowNamedFloatingPointLiterals' (see https://docs.microsoft.com/dotnet/api/system.text.json.serialization.jsonnumberhandling).".into());
        }
        Ok(state)
    }

    fn tag_value(&self, value: &TagValue) -> Json {
        match value {
            TagValue::String(value) => value.as_str().into(),
            TagValue::Bool(value) => (*value).into(),
            TagValue::Integer(value) => (*value).into(),
            TagValue::Number(value) if value.is_finite() => number(*value),
            TagValue::Parameterized(v) => {
                Json::object(self.argument_fields(&v.name, &v.positional_args, &v.named_args))
            }
            TagValue::Number(_) => {
                self.non_finite_tag.set(true);
                Json::Null
            }
        }
    }

    fn tag_fields(&self, value: &Tag) -> [(&'static str, Json); 3] {
        self.argument_fields(&value.name, &value.positional_args, &value.named_args)
    }

    fn argument_fields(
        &self,
        name: &str,
        positional: &[TagValue],
        named: &[(String, TagValue)],
    ) -> [(&'static str, Json); 3] {
        [
            ("name", name.into()),
            (
                "positionalArgs",
                array(positional, |arg| self.tag_value(arg)),
            ),
            (
                "namedArgs",
                Json::Object(
                    named
                        .iter()
                        .map(|(key, arg)| (key.clone(), self.tag_value(arg)))
                        .collect(),
                ),
            ),
        ]
    }

    fn tag(&self, value: &Tag) -> Json {
        let mut data = Json::object(self.tag_fields(value));
        if let (Some(key), Json::Object(fields)) = (value.duplicate_named_args.first(), &mut data) {
            fields.push(("duplicate".into(), key.as_str().into()));
        }
        data
    }

    // Attach declarative defaults only. Never dispatch a sibling voice or action.
    fn tag_by_id(&self, id: TagId) -> Json {
        let tag = &self.script[id];
        let mut data = self.tag(tag);
        if !tag.name.eq_ignore_ascii_case("portraitEnter") {
            return data;
        }
        let key = tag
            .positional_args
            .first()
            .or_else(|| ktory_core::ast::get_ci(&tag.named_args, "speaker"));
        if let Some(TagValue::String(name)) = key {
            if let (Some(speaker), Json::Object(fields)) = (
                self.script
                    .speaker_for_tag(id, name)
                    .filter(|s| s.id.as_deref() == Some(name)),
                &mut data,
            ) {
                let defaults = speaker.default_tags.iter().map(|&id| &self.script[id]);
                if let Some(default) = defaults
                    .clone()
                    .find(|t| t.name.eq_ignore_ascii_case("portrait"))
                {
                    fields.push(("speakerPortrait".into(), self.tag(default)));
                }
                if let Some(expression) = defaults.rev().find_map(|t| default_expression(t, name)) {
                    fields.push(("speakerExpression".into(), expression.into()));
                }
            }
        }
        data
    }

    fn segment(&self, value: &ResolvedTextSegment) -> Json {
        match value {
            ResolvedTextSegment::Text {
                content,
                is_literal,
            } => Json::object([
                ("kind", "text".into()),
                ("content", content.as_str().into()),
                ("isLiteral", (*is_literal).into()),
            ]),
            ResolvedTextSegment::Tag(tag) => {
                let [name, positional, named] = self.tag_fields(tag);
                Json::object([("kind", "tag".into()), name, positional, named])
            }
            ResolvedTextSegment::EndTag { name } => {
                Json::object([("kind", "endTag".into()), ("name", name.as_str().into())])
            }
        }
    }

    fn resolved(&self, value: &ResolvedLocalizedValue) -> Json {
        Json::object([
            ("content", value.content.as_str().into()),
            (
                "segments",
                optional(value.segments.as_deref(), |segments| {
                    array(segments, |segment| self.segment(segment))
                }),
            ),
            (
                "requestedLanguage",
                optional(value.requested_language.as_deref(), Json::from),
            ),
            (
                "actualLanguage",
                optional(value.actual_language.as_deref(), Json::from),
            ),
        ])
    }

    fn localized(&self, value: &LocalizedTextOutput) -> Json {
        Json::object([
            ("primary", self.resolved(&value.primary)),
            (
                "secondary",
                optional(value.secondary.as_ref(), |secondary| {
                    self.resolved(secondary)
                }),
            ),
        ])
    }

    pub fn tags(&self, ids: &[TagId]) -> Json {
        array(ids, |&id| self.tag_by_id(id))
    }

    pub fn payload(&self, value: &TextPayload) -> Json {
        let speaker = value.speaker_name.as_ref().map(|name| &name.primary);
        located!(
            Json::object([
                ("stepId", value.step_id.as_str().into()),
                ("presentationId", value.presentation_id.into()),
                ("stepType", (value.step_type as u32).into()),
                ("lineNumber", value.line_number.into()),
                ("text", self.localized(&value.text)),
                (
                    "speakerName",
                    optional(value.speaker_name.as_ref(), |name| self.localized(name)),
                ),
                (
                    "speakerId",
                    optional(value.speaker_id.as_deref(), Json::from),
                ),
                (
                    "speaker",
                    optional(speaker.map(|name| name.content.as_str()), Json::from),
                ),
                (
                    "speakerActualLanguage",
                    optional(
                        speaker.and_then(|name| name.actual_language.as_deref()),
                        Json::from,
                    ),
                ),
                ("content", value.content().into()),
                (
                    "actualLanguage",
                    optional(value.text.primary.actual_language.as_deref(), Json::from),
                ),
                (
                    "requestedLanguage",
                    optional(value.text.primary.requested_language.as_deref(), Json::from),
                ),
                ("tags", self.tags(&value.tags)),
                ("isNarration", value.is_narration().into()),
                ("autoPolicy", optional(value.auto_policy, auto_policy)),
                ("isAuto", value.is_auto().into()),
            ]),
            value.file_path.as_deref(),
        )
    }

    fn choice_option(&self, value: &ChoiceOption) -> Json {
        located!(
            Json::object([
                ("id", value.id.as_str().into()),
                ("lineNumber", value.line_number.into()),
                ("text", self.localized(&value.text)),
                (
                    "actualLanguage",
                    optional(value.text.primary.actual_language.as_deref(), Json::from),
                ),
                (
                    "requestedLanguage",
                    optional(value.text.primary.requested_language.as_deref(), Json::from),
                ),
                ("label", value.label().into()),
                ("marker", value.marker.to_string().into()),
                ("isConsumed", value.is_consumed.into()),
                ("canSelect", value.can_select.into()),
                ("tags", self.tags(&value.tags)),
            ]),
            value.file_path.as_deref(),
        )
    }

    pub fn choice(&self, value: &ChoicePayload) -> Json {
        located!(
            Json::object([
                ("lineNumber", value.line_number.into()),
                ("presentationId", value.presentation_id.into()),
                ("containerName", value.container_name.as_str().into()),
                ("isLoop", value.is_loop.into()),
                ("tags", self.tags(&value.tags)),
                (
                    "options",
                    array(&value.options, |entry| self.choice_option(entry)),
                ),
                ("selectableCount", value.selectable_count().into()),
            ]),
            value.file_path.as_deref(),
        )
    }

    pub fn presentation(&self, value: &LanePresentation) -> Json {
        Json::Object(Self::presentation_fields_with(
            &value.metadata(),
            Some((
                optional(value.payload.as_ref(), |p| self.payload(p)),
                optional(value.choice.as_ref(), |c| self.choice(c)),
            )),
        ))
    }

    #[cfg(test)]
    pub(crate) fn presentation_fields(value: &LanePresentation) -> Vec<(String, Json)> {
        Self::presentation_metadata_fields(&value.metadata())
    }

    pub(crate) fn presentation_metadata_fields(
        value: &LanePresentationMetadata<'_>,
    ) -> Vec<(String, Json)> {
        Self::presentation_fields_with(value, None)
    }

    #[inline(never)]
    fn presentation_fields_with(
        value: &LanePresentationMetadata<'_>,
        extra: Option<(Json, Json)>,
    ) -> Vec<(String, Json)> {
        let mut fields = Vec::with_capacity(if extra.is_some() { 9 } else { 7 });
        push_field(&mut fields, "laneId", value.lane_id.into());
        push_field(&mut fields, "laneName", value.lane_name.into());
        push_field(&mut fields, "isMain", value.is_main.into());
        push_field(
            &mut fields,
            "token",
            Json::object([
                ("sessionId", value.session_id.into()),
                ("presentationId", value.presentation_id.into()),
            ]),
        );
        push_field(&mut fields, "status", status_number(value.status).into());
        if let Some((payload, choice)) = extra {
            push_field(&mut fields, "payload", payload);
            push_field(&mut fields, "choice", choice);
        }
        push_field(
            &mut fields,
            "autoPolicy",
            optional(value.auto_policy, auto_policy),
        );
        push_field(&mut fields, "requiresInput", value.requires_input.into());
        fields
    }

    pub fn lane_tags(&self, value: &LaneTagDispatch) -> Json {
        located!(
            Json::object([
                ("sessionId", value.session_id.as_str().into()),
                ("laneId", value.lane_id.as_str().into()),
                ("laneName", value.lane_name.as_str().into()),
                ("isMain", value.is_main.into()),
                ("lineNumber", value.line_number.into()),
                ("tags", self.tags(&value.tags)),
                (
                    "currentPayload",
                    optional(value.current_payload.as_ref(), |p| self.payload(p)),
                ),
            ]),
            value.file_path.as_deref(),
        )
    }

    pub fn output(&self, value: &StoryOutput) -> Json {
        Json::object([
            ("kind", (value.kind as u32).into()),
            ("sequence", value.sequence.into()),
            ("sessionId", value.session_id.as_str().into()),
            ("trackId", value.track_id.as_str().into()),
            (
                "trackName",
                optional(value.track_name.as_deref(), Json::from),
            ),
            ("isMain", value.is_main.into()),
            ("token", token(&value.token)),
            (
                "payload",
                optional(value.payload.as_ref(), |p| self.payload(p)),
            ),
            (
                "choice",
                optional(value.choice.as_ref(), |c| self.choice(c)),
            ),
            ("languageChange", (value.language_change as u32).into()),
        ])
    }
}

#[cfg(feature = "project-lint")]
pub fn merge_project_declarations(json: &str) -> Result<ktory_core::MergeResult, &'static str> {
    let mut files = Vec::<(String, String)>::new();
    let Ok(input) = Json::parse(json) else {
        return Err("Invalid project declaration JSON.");
    };
    let entries = match input {
        Json::Null => Vec::new(),
        Json::Object(entries) => entries,
        _ => return Err("Expected an object of declaration paths and JSON strings."),
    };
    for (path, value) in entries {
        let source = match value {
            Json::String(source) => source,
            // The C# dictionary deserializer allows null values; declaration
            // parsing treats a null source as an empty JSON string.
            Json::Null => String::new(),
            _ => return Err("Expected a declaration JSON string or null."),
        };
        if let Some((_, previous)) = files.iter_mut().find(|(key, _)| key == &path) {
            *previous = source;
        } else {
            files.push((path, source));
        }
    }
    Ok(ktory_core::TagDeclarations::merge(&files))
}

#[cfg(feature = "project-lint")]
pub fn inspect_declarations(json: &str) -> Json {
    match merge_project_declarations(json) {
        Ok(merged) => {
            ktory_core::TagDeclarations::editor_metadata_json(merged.declarations.as_ref())
        }
        Err(message) => Json::object([("error", message.into())]),
    }
}

#[cfg(feature = "project-lint")]
pub fn lint_project(script: &str, json: &str) -> Json {
    let merged = match merge_project_declarations(json) {
        Ok(merged) => merged,
        Err(message) => return Json::object([("error", message.into())]),
    };
    Json::object([
        (
            "scriptDiagnostics",
            array(
                &ktory_core::lint(script, merged.declarations.as_ref()),
                ktory_core::Diagnostic::dump,
            ),
        ),
        (
            "declarationDiagnostics",
            Json::Array(
                merged
                    .diagnostics
                    .iter()
                    .map(|d| {
                        Json::object([
                            ("path", d.path.clone().into()),
                            ("diagnostic", d.diagnostic.dump()),
                        ])
                    })
                    .collect(),
            ),
        ),
    ])
}

// The last expression addressed to the declaring speaker is its own default.
fn default_expression<'a>(tag: &'a Tag, speaker: &str) -> Option<&'a str> {
    if !tag.name.eq_ignore_ascii_case("expression")
        || !tag.duplicate_named_args.is_empty()
        || tag.positional_args.len() > 2
    {
        return None;
    }
    let mut id = tag.positional_args.first();
    let mut target = tag.positional_args.get(1);
    for (k, v) in &tag.named_args {
        if k.eq_ignore_ascii_case("id") && id.is_none() {
            id = Some(v);
        } else if k.eq_ignore_ascii_case("speaker") && target.is_none() {
            target = Some(v);
        } else {
            return None;
        }
    }
    if target.is_some_and(|s| !matches!(s, TagValue::String(name) if name == speaker)) {
        return None;
    }
    match id? {
        TagValue::String(value) if !value.trim().is_empty() => Some(value),
        _ => None,
    }
}

#[cfg(test)]
mod parameterized_tests {
    use super::*;

    #[test]
    fn delivery_and_current_payload_share_the_structured_value_shape() {
        let mut session = ktory_core::Sequencer::from_source(
            ": line .cue(point(1,-2), animation=fade(from=0.25, to=1, reverse=false), label='fade()')",
        )
        .unwrap();
        let turn = session.start(None, None, None).unwrap();
        let shape = StateJson::new(session.script());
        let tags = shape.tags(&turn.tag_dispatches.concat());
        let expected = Json::parse(
            r#"[{"name":"cue","positionalArgs":[{"name":"point","positionalArgs":[1,-2],"namedArgs":{}}],"namedArgs":{"animation":{"name":"fade","positionalArgs":[],"namedArgs":{"from":0.25,"to":1,"reverse":false}},"label":"fade()"}}]"#,
        )
        .unwrap();
        assert_eq!(tags, expected);
        let payload = shape.payload(session.current_payload().unwrap());
        assert_eq!(shape.finish(payload).unwrap().get("tags"), Some(&expected));
    }
}
