use crate::ordinal_cmp;
use ktory_core::{
    Script,
    ast::{Tag, TagId, TagValue},
    dotnet,
    runtime::{
        AutoAdvanceSource, AutoPolicyData, CallFrameType, ChoicePayload, EvaluationRequest,
        ExecutionStatus, ExecutionTrace, LanePresentation, LanguageRefreshChange,
        LocalizedTextOutput, PresentationController, PresentationDeliveryKind, PresentationPhase,
        PresentationResult, PresentationToken, ResolvedLocalizedValue, ResolvedTextSegment,
        Sequencer, StepType, StoryOutputKind, TextPayload, TraceKind, TurnDeliveryKind, TurnResult,
    },
};
use serde_json::{Map, Number, Value, json};
use std::collections::HashMap;

/// Case-local identity mapping. A replaced script can leave named tokens whose
/// original session must still resolve to the same placeholder.
#[derive(Default)]
pub(crate) struct Formatter {
    sessions: HashMap<String, String>,
    steps: HashMap<String, String>,
    fingerprints: HashMap<String, String>,
}

impl Formatter {
    pub(crate) fn normalize(&mut self, mut value: Value) -> Value {
        self.visit(&mut value);
        value
    }

    fn visit(&mut self, value: &mut Value) {
        match value {
            Value::Object(object) => {
                let input_ignored =
                    object.get("kind").and_then(Value::as_str) == Some("inputIgnored");
                let mut fields: Vec<_> = object.iter_mut().collect();
                fields.sort_by(|(a, _), (b, _)| ordinal_cmp(a, b));
                for (key, value) in fields {
                    match (key.as_str(), value) {
                        ("sessionId", Value::String(id)) => {
                            *id = placeholder(&mut self.sessions, "session", id);
                        }
                        ("stepId", Value::String(id)) => {
                            *id = placeholder(&mut self.steps, "step", id);
                        }
                        ("scriptFingerprint", Value::String(id)) => {
                            *id = placeholder(
                                &mut self.fingerprints,
                                "fingerprint",
                                &id.to_ascii_lowercase(),
                            );
                        }
                        ("message", Value::String(message)) if input_ignored => {
                            *message = self.input_ignored_message(message);
                        }
                        ("kind" | "previous" | "next", Value::String(kind)) => {
                            *kind = node_kind(kind);
                        }
                        ("status" | "type", Value::String(name)) => {
                            *name = camel_case(name);
                        }
                        ("namedArgs", _) => {}
                        (_, value) => self.visit(value),
                    }
                }
            }
            Value::Array(values) => values.iter_mut().for_each(|value| self.visit(value)),
            _ => {}
        }
    }

    fn input_ignored_message(&mut self, message: &str) -> String {
        // Session tokens use a 32-digit lowercase hexadecimal ID followed by
        // the numeric presentation ID. The invalidated session has no ID.
        let mut result = String::new();
        let mut copied = 0;
        for (colon, _) in message.match_indices(':') {
            let Some(start) = colon.checked_sub(32) else {
                continue;
            };
            let Some(id) = message.get(start..colon) else {
                continue;
            };
            let tail = &message[colon + 1..];
            let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
            if id
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
                && !message[..start]
                    .chars()
                    .next_back()
                    .is_some_and(dotnet::word)
                && digits > 0
                && !tail[digits..].chars().next().is_some_and(dotnet::word)
            {
                result.push_str(&message[copied..start]);
                result.push_str(&placeholder(&mut self.sessions, "session", id));
                copied = colon;
            }
        }
        result.push_str(&message[copied..]);
        result
    }
}

fn placeholder(ids: &mut HashMap<String, String>, prefix: &str, value: &str) -> String {
    if value.is_empty() {
        return String::new();
    }
    let next = ids.len() + 1;
    ids.entry(value.to_owned())
        .or_insert_with(|| format!("${prefix}{next}"))
        .clone()
}

fn node_kind(value: &str) -> String {
    match value {
        "None" => "none".into(),
        "TextStep" => "text".into(),
        "DirectiveStep" => "directive".into(),
        "ContainerStep" => "container".into(),
        "ConditionalStep" => "conditional".into(),
        "ControlFlowStep" => "controlFlow".into(),
        "step list" => "stepList".into(),
        _ => {
            if let Some(option) = value.strip_prefix("option ") {
                format!("option:{option}")
            } else if let Some(flow) = value.strip_prefix("flow ") {
                format!("flow:{}", camel_case(flow))
            } else {
                value.to_owned()
            }
        }
    }
}

fn camel_case(value: &str) -> String {
    let mut chars = value.chars().peekable();
    let mut result = String::new();
    while let Some(ch) = chars.next() {
        if !ch.is_uppercase()
            || (!result.is_empty()
                && chars
                    .peek()
                    .is_some_and(|next| !next.is_uppercase() && *next != ' '))
        {
            result.push(ch);
            result.extend(chars);
            break;
        }
        result.extend(ch.to_lowercase());
    }
    result
}

fn array<T>(values: &[T], map: impl FnMut(&T) -> Value) -> Value {
    Value::Array(values.iter().map(map).collect())
}

fn option<T>(value: Option<&T>, map: impl FnOnce(&T) -> Value) -> Value {
    value.map_or(Value::Null, map)
}

fn number(value: f64) -> Value {
    if value == 0.0 {
        return Value::Number(0.into());
    }
    // The .NET serializer and serde_json round shortest-decimal ties to even.
    Number::from_f64(value).map_or_else(|| Value::String(dotnet::format_f64(value)), Value::Number)
}

pub(crate) fn snapshot(raw: &str) -> Result<Value, String> {
    fn normalize_numbers(value: &mut Value) {
        match value {
            Value::Object(fields) => fields.values_mut().for_each(normalize_numbers),
            Value::Array(values) => values.iter_mut().for_each(normalize_numbers),
            Value::Number(raw) => {
                if let Some(integer) = raw.as_i64() {
                    *raw = integer.into();
                } else if let Some(float) = raw.as_f64() {
                    *value = number(float);
                }
            }
            _ => {}
        }
    }

    let mut value =
        serde_json::from_str(raw).map_err(|error| format!("Invalid exported snapshot: {error}"))?;
    normalize_numbers(&mut value);
    Ok(value)
}

fn tag_value(value: &TagValue) -> Value {
    match value {
        TagValue::String(value) => json!(value),
        TagValue::Bool(value) => json!(value),
        TagValue::Integer(value) => json!(value),
        TagValue::Number(value) => number(*value),
        TagValue::Parameterized(v) => arguments(&v.name, &v.positional_args, &v.named_args),
    }
}

fn tag(value: &Tag) -> Value {
    arguments(&value.name, &value.positional_args, &value.named_args)
}

fn arguments(name: &str, positional: &[TagValue], named: &[(String, TagValue)]) -> Value {
    let named_args: Map<_, _> = named
        .iter()
        .map(|(key, value)| (key.clone(), tag_value(value)))
        .collect();
    json!({
        "name": name,
        "positionalArgs": array(positional, tag_value),
        "namedArgs": named_args,
    })
}

fn resolved(value: &ResolvedLocalizedValue) -> Value {
    json!({
        "content": value.content,
        "requestedLanguage": value.requested_language,
        "actualLanguage": value.actual_language,
        "segments": option(value.segments.as_ref(), |segments| {
            // Preserve the legacy conformance shape for streams of only text and literal fences.
            let mixed = segments.iter().any(|segment| !matches!(segment, ResolvedTextSegment::Text { .. }));
            array(segments, |segment| match segment {
                ResolvedTextSegment::Text { content, is_literal } => {
                    let mut value = json!({ "content": content, "isLiteral": is_literal });
                    if mixed {
                        value["kind"] = json!("text");
                    }
                    value
                }
                ResolvedTextSegment::Tag(value) => {
                    let mut value = tag(value);
                    value["kind"] = json!("tag");
                    value
                }
                ResolvedTextSegment::EndTag { name } => json!({ "kind": "endTag", "name": name }),
            })
        }),
    })
}

fn localized(value: &LocalizedTextOutput) -> Value {
    json!({
        "primary": resolved(&value.primary),
        "secondary": option(value.secondary.as_ref(), resolved),
    })
}

fn auto_policy(value: &AutoPolicyData) -> Value {
    json!({
        "enabled": value.enabled,
        "useEstimatedReadingTime": value.use_estimated_reading_time,
        "defaultWaitSeconds": number(value.default_wait_seconds),
    })
}

fn request(value: &EvaluationRequest) -> Value {
    json!({
        "requestId": value.request_id,
        "sessionId": value.session_id,
        "expression": value.expression,
        "lineNumber": value.line_number,
        "columnNumber": value.column_number,
    })
}

fn tags(script: &Script, values: &[TagId]) -> Value {
    array(values, |id| tag(&script[*id]))
}

fn token(value: &PresentationToken) -> Value {
    json!({
        "sessionId": value.session_id,
        "presentationId": value.presentation_id,
    })
}

fn payload(script: &Script, value: &TextPayload) -> Value {
    json!({
        "stepId": value.step_id,
        "presentationId": value.presentation_id,
        "stepType": match value.step_type {
            StepType::Text => "text",
            StepType::Directive => "directive",
        },
        "lineNumber": value.line_number,
        "text": localized(&value.text),
        "speakerName": option(value.speaker_name.as_ref(), localized),
        "speakerId": value.speaker_id,
        "tags": tags(script, &value.tags),
        "isNarration": value.is_narration(),
        "autoPolicy": option(value.auto_policy.as_ref(), auto_policy),
        "isAuto": value.is_auto(),
    })
}

fn choice(script: &Script, value: &ChoicePayload) -> Value {
    json!({
        "presentationId": value.presentation_id,
        "lineNumber": value.line_number,
        "containerName": value.container_name,
        "isLoop": value.is_loop,
        "tags": tags(script, &value.tags),
        "selectableCount": value.selectable_count(),
        "options": array(&value.options, |entry| json!({
            "id": entry.id,
            "lineNumber": entry.line_number,
            "text": localized(&entry.text),
            "marker": entry.marker,
            "isConsumed": entry.is_consumed,
            "canSelect": entry.can_select,
            "tags": tags(script, &entry.tags),
        })),
    })
}

fn status(value: ExecutionStatus) -> &'static str {
    match value {
        ExecutionStatus::Ready => "ready",
        ExecutionStatus::SuspendedAtBeat => "suspendedAtBeat",
        ExecutionStatus::AwaitingChoice => "awaitingChoice",
        ExecutionStatus::Completed => "completed",
        ExecutionStatus::Error => "error",
        ExecutionStatus::WaitingForClock => "waitingForClock",
        ExecutionStatus::WaitingForTrack => "waitingForTrack",
        ExecutionStatus::WaitingForEvaluation => "waitingForEvaluation",
    }
}

fn lane(script: &Script, value: &LanePresentation) -> Value {
    json!({
        "laneId": value.lane_id,
        "laneName": value.lane_name,
        "isMain": value.is_main,
        "token": token(&value.token),
        "status": status(value.status),
        "payload": option(value.payload.as_ref(), |p| payload(script, p)),
        "choice": option(value.choice.as_ref(), |c| choice(script, c)),
        "autoPolicy": option(value.auto_policy.as_ref(), auto_policy),
        "requiresInput": value.requires_input,
    })
}

fn diagnostic(value: &ExecutionTrace, argument: Option<&str>) -> Value {
    let kind = match value.kind {
        TraceKind::Node => "node",
        TraceKind::Tag => "tag",
        TraceKind::Choice => "choice",
        TraceKind::Call => "call",
        TraceKind::Return => "return",
        TraceKind::Jump => "jump",
        TraceKind::End => "end",
        TraceKind::Error => "error",
        TraceKind::Warning => "warning",
        TraceKind::InputIgnored => "inputIgnored",
    };
    let message = match (value.kind, argument) {
        (TraceKind::Node, _) => node_kind(&value.message),
        (TraceKind::Error, Some(argument)) => format!("argument:{argument}"),
        _ => value.message.clone(),
    };
    json!({
        "kind": kind,
        "block": value.block,
        "lineNumber": value.line_number,
        "laneId": value.lane_id,
        "laneName": value.lane_name,
        "message": message,
    })
}

pub(crate) fn turn(value: &TurnResult, argument: Option<&str>, session: &Sequencer) -> Value {
    let script = session.script();
    json!({
        "outputs": array(&value.outputs, |output| json!({
            "kind": match output.kind {
                StoryOutputKind::Content => "content",
                StoryOutputKind::LanguageRefresh => "languageRefresh",
                StoryOutputKind::TrackEnded => "trackEnded",
                StoryOutputKind::SessionEnded => "sessionEnded",
                StoryOutputKind::SnapshotRestored => "snapshotRestored",
            },
            "sequence": output.sequence,
            "sessionId": output.session_id,
            "trackId": output.track_id,
            "trackName": output.track_name,
            "isMain": output.is_main,
            "token": token(&output.token),
            "payload": option(output.payload.as_ref(), |p| payload(script, p)),
            "choice": option(output.choice.as_ref(), |c| choice(script, c)),
            "languageChange": match output.language_change {
                LanguageRefreshChange::Unchanged => "unchanged",
                LanguageRefreshChange::SecondaryOnly => "secondaryOnly",
                LanguageRefreshChange::PrimaryChanged => "primaryChanged",
            },
        })),
        "tagDispatches": array(&value.tag_dispatches, |dispatch| tags(script, dispatch)),
        "laneTagDispatches": array(&value.lane_tag_dispatches, |dispatch| json!({
            "sessionId": dispatch.session_id,
            "laneId": dispatch.lane_id,
            "laneName": dispatch.lane_name,
            "isMain": dispatch.is_main,
            "lineNumber": dispatch.line_number,
            "tags": tags(script, &dispatch.tags),
            "currentPayload": option(dispatch.current_payload.as_ref(), |p| payload(script, p)),
        })),
        "diagnostics": array(&value.diagnostics, |trace| diagnostic(trace, argument)),
        "clockResetRequests": array(&value.clock_reset_requests, |reset| json!({
            "sessionId": reset.session_id,
            "sourceName": reset.source_name,
            "clockId": reset.clock_id,
            "lineNumber": reset.line_number,
        })),
        "deliveries": array(&value.deliveries, |delivery| json!({
            "kind": match delivery.kind {
                TurnDeliveryKind::Output => "output",
                TurnDeliveryKind::LaneTags => "laneTags",
                TurnDeliveryKind::Diagnostic => "diagnostic",
                TurnDeliveryKind::ClockReset => "clockReset",
            },
            "index": delivery.index,
        })),
        "evaluationRequests": array(&value.evaluation_requests, request),
    })
}

pub(crate) fn presentation(value: &PresentationResult, session: &Sequencer) -> Value {
    use PresentationDeliveryKind::*;
    json!({
        "deliveries": array(&value.deliveries, |delivery| {
            let mut record = json!({
                "token": token(&delivery.token),
                "turn": null,
                "status": null,
                "presentations": null,
                "advanceCount": null,
            });
            let kind = match &delivery.kind {
                AdvanceRequested => "advanceRequested",
                FastForwardRequested(value) => {
                    record["status"] = json!(status(*value));
                    "fastForwardRequested"
                }
                HideRequested => "hideRequested",
                LanguageRefreshed => "languageRefreshed",
                BeatChanged { status: execution, presentations }
                | PresentationsChanged { status: execution, presentations } => {
                    record["status"] = json!(status(*execution));
                    record["presentations"] = array(presentations, |entry| lane(session.script(), entry));
                    if matches!(delivery.kind, BeatChanged { .. }) {
                        "beatChanged"
                    } else {
                        "presentationsChanged"
                    }
                }
                TurnCompleted(value) => {
                    record["turn"] = turn(value, None, session);
                    "turnCompleted"
                }
                BatchAdvanceLimitReached(count) => {
                    record["advanceCount"] = json!(count);
                    "batchAdvanceLimitReached"
                }
            };
            record["kind"] = json!(kind);
            record
        }),
    })
}

fn policy(controller: &PresentationController, session: &Sequencer) -> Value {
    let lock = controller.fast_forward_lock_duration();
    json!({
        "token": token(controller.current_presentation_token()),
        "phase": match controller.phase() {
            PresentationPhase::Idle => "idle",
            PresentationPhase::Printing => "printing",
            PresentationPhase::Holding => "holding",
            PresentationPhase::Completed => "completed",
        },
        "elapsedInPhase": number(controller.elapsed_in_phase()),
        "queuedAdvance": controller.queued_advance(),
        "canFastForward": controller.can_fast_forward(),
        "fastForwardLockDuration": number(if lock == f64::MAX { f64::INFINITY } else { lock }),
        "fastForwardLockRemaining": number(controller.fast_forward_lock_remaining()),
        "holdDuration": number(controller.hold_duration()),
        "autoAdvanceOnHoldEnd": controller.auto_advance_on_hold_end(),
        "allowClickInterruptHold": controller.allow_click_interrupt_hold(),
        "minimumHoldDuration": number(controller.minimum_hold_duration()),
        "autoAdvanceDuration": number(controller.auto_advance_duration()),
        "minimumHoldRemaining": number(controller.minimum_hold_remaining()),
        "autoAdvanceRemaining": number(controller.auto_advance_remaining()),
        "usesEstimatedWait": controller.uses_estimated_wait(),
        "usesEstimatedAuto": controller.uses_estimated_auto(),
        "autoAdvanceSource": match controller.auto_advance_source() {
            AutoAdvanceSource::None => "None",
            AutoAdvanceSource::Directive => "#",
            AutoAdvanceSource::AutoRegion => "#AUTO",
            AutoAdvanceSource::Next => ".next",
        },
        "canHandleUserClick": controller.can_handle_user_click(session),
        "hasDeferredAdvance": controller.has_deferred_advance(),
    })
}

pub(crate) fn state(
    session: &Sequencer,
    controller: Option<&PresentationController>,
    multi_has_deferred_advance: Option<bool>,
) -> Value {
    let script = session.script();
    let mut visited: Vec<_> = session.visited_item_ids().iter().collect();
    visited.sort_by(|a, b| ordinal_cmp(a, b));
    json!({
        "status": status(session.status()),
        "token": token(&session.current_presentation_token()),
        "requestedLanguage": session.requested_language(),
        "defaultLanguage": session.default_language(),
        "secondaryLanguage": session.secondary_language(),
        "block": session.current_block_label(),
        "lineNumber": session.current_line_number(),
        "node": node_kind(session.current_node_type()),
        "payload": option(session.current_payload(), |p| payload(script, p)),
        "choice": option(session.current_choice(), |c| choice(script, c)),
        "autoPolicy": option(session.active_auto_policy().as_ref(), auto_policy),
        "visitedItemIds": visited,
        "calls": array(&session.get_call_stack_snapshot(), |frame| json!({
            "block": frame.block,
            "resumeLine": frame.resume_line,
            "type": match frame.frame_type {
                CallFrameType::SectionCall => "sectionCall",
                CallFrameType::InlineBranch => "inlineBranch",
                CallFrameType::ConditionalBranch => "conditionalBranch",
            },
            "returnsToContainer": frame.returns_to_container,
        })),
        "loops": array(&session.get_active_loops_snapshot(), |entry| json!({
            "block": entry.block,
            "lineNumber": entry.line_number,
            "iteration": entry.iteration,
            "limit": entry.limit,
        })),
        "active": array(&session.get_active_presentations(), |entry| lane(script, entry)),
        "retained": array(&session.get_retained_presentations(), |entry| lane(script, entry)),
        "elapsedSeconds": number(session.elapsed_seconds()),
        "clocks": array(&session.get_clocks(), |clock| json!({
            "clockId": clock.clock_id,
            "name": clock.name,
            "sourceName": clock.source_name,
            "ownerLaneId": clock.owner_lane_id,
            "isExternal": clock.is_external,
            "position": clock.position.map_or(Value::Null, number),
            "declaredAtElapsedSeconds": number(clock.declared_at_elapsed_seconds),
            "lineNumber": clock.line_number,
        })),
        "clockGates": array(&session.get_pending_clock_gates(), |gate| json!({
            "laneId": gate.lane_id,
            "laneName": gate.lane_name,
            "token": token(&gate.token),
            "clockName": gate.clock_name,
            "clockId": gate.clock_id,
            "sourceName": gate.source_name,
            "clockPosition": gate.clock_position.map_or(Value::Null, number),
            "position": number(gate.position),
            "lineNumber": gate.line_number,
        })),
        "evaluationRequests": array(session.get_pending_evaluations(), request),
        "presentation": option(controller, |controller| policy(controller, session)),
        "multiHasDeferredAdvance": multi_has_deferred_advance,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary64_observations_round_shortest_decimal_ties_to_even() {
        let expected = serde_json::from_str("246838698135870.62").unwrap();
        let actual = number(246_838_698_135_870.62);
        assert!(crate::compare(&expected, &actual, "$", &mut 0).is_none());
        assert_eq!(number(-0.0), json!(0));
        assert_eq!(number(f64::INFINITY), json!("Infinity"));
        assert_eq!(number(f64::NEG_INFINITY), json!("-Infinity"));
        assert_eq!(number(f64::NAN), json!("NaN"));
    }

    #[test]
    fn identities_follow_utf16_field_order_across_turns() {
        let mut formatter = Formatter::default();
        let first = "0123456789abcdef0000000000000001";
        let second = "0123456789abcdef0000000000000002";
        let value = formatter.normalize(json!({
            "\u{e000}": {"sessionId": second, "stepId": "two"},
            "😀": {"sessionId": first, "stepId": "one"},
            "namedArgs": {"sessionId": "user data", "status": "Ready"},
        }));
        assert_eq!(
            value["😀"],
            json!({"sessionId": "$session1", "stepId": "$step1"})
        );
        assert_eq!(
            value["\u{e000}"],
            json!({"sessionId": "$session2", "stepId": "$step2"})
        );
        assert_eq!(
            value["namedArgs"],
            json!({"sessionId": "user data", "status": "Ready"})
        );

        let value = formatter.normalize(json!({
            "kind": "inputIgnored",
            "message": format!("Ignored Step for presentation {second}:1; current presentation is {first}:2 (SuspendedAtBeat)."),
        }));
        assert_eq!(
            value["message"],
            "Ignored Step for presentation $session2:1; current presentation is $session1:2 (SuspendedAtBeat)."
        );
    }
}
