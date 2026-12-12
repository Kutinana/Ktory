use godot::prelude::*;
use ktory_bridge::{self as shape, StateJson};
use ktory_core::{
    json::Json,
    runtime::{
        ChoicePayload, EvaluationRequest, LaneTagDispatch, PresentationToken, Sequencer,
        TextPayload, TraceKind, TurnDeliveryKind, TurnResult,
    },
    Diagnostic, Script, TagDeclarations,
};

pub(crate) fn dictionary(value: Json) -> VarDictionary {
    let mut result = VarDictionary::new();
    if let Json::Object(entries) = value {
        for (key, value) in entries {
            result.set(key.as_str(), &variant(value));
        }
    }
    result
}

pub(crate) fn project_bundle(files: &VarDictionary) -> Result<ktory_core::ProjectBundle, String> {
    let files = files
        .iter_shared()
        .map(|(path, source)| Ok((string(&path)?, string(&source)?)))
        .collect::<Result<_, String>>()?;
    Ok(ktory_core::ProjectBundle { files })
}

fn array(values: impl IntoIterator<Item = Json>) -> VarArray {
    let mut result = VarArray::new();
    for value in values {
        result.push(&variant(value));
    }
    result
}

fn variant(value: Json) -> Variant {
    match value {
        Json::Null => Variant::nil(),
        Json::Bool(value) => value.to_variant(),
        Json::Number(value) => value.parse::<i64>().map_or_else(
            |_| {
                value
                    .parse::<f64>()
                    .ok()
                    .filter(|value| value.is_finite())
                    .map_or_else(Variant::nil, |value| value.to_variant())
            },
            |value| value.to_variant(),
        ),
        Json::String(value) => GString::from(value.as_str()).to_variant(),
        Json::Utf16String(units) => {
            GString::from(String::from_utf16_lossy(&units).as_str()).to_variant()
        }
        Json::Array(values) => array(values).to_variant(),
        Json::Object(_) => dictionary(value).to_variant(),
    }
}

pub(crate) fn line(script: &Script, value: &TextPayload, id: &PresentationToken) -> VarDictionary {
    let mut result = dictionary(StateJson::new(script).payload(value));
    result.set("token", &token(id).to_variant());
    result
}

pub(crate) fn choice(
    script: &Script,
    value: &ChoicePayload,
    id: &PresentationToken,
) -> VarDictionary {
    let mut result = dictionary(StateJson::new(script).choice(value));
    result.set("token", &token(id).to_variant());
    result
}

pub(crate) fn tags(script: &Script, value: &LaneTagDispatch) -> VarDictionary {
    dictionary(StateJson::new(script).lane_tags(value))
}

pub(crate) fn evaluations(values: &[EvaluationRequest]) -> VarArray {
    array(values.iter().map(shape::evaluation))
}

pub(crate) fn token(value: &PresentationToken) -> VarDictionary {
    dictionary(shape::token(value))
}

pub(crate) fn error(message: &str) -> VarDictionary {
    vdict! { "error" => message }
}

pub(crate) fn turn(session: &Sequencer, value: &TurnResult) -> VarDictionary {
    let shape = StateJson::new(session.script());
    let deliveries = value.deliveries.iter().map(|delivery| {
        let index = delivery.index;
        let (kind, value) = match delivery.kind {
            TurnDeliveryKind::Output => ("output", shape.output(&value.outputs[index])),
            TurnDeliveryKind::LaneTags => {
                ("tags", shape.lane_tags(&value.lane_tag_dispatches[index]))
            }
            TurnDeliveryKind::Diagnostic => {
                let trace = &value.diagnostics[index];
                let diagnostic = Json::object([
                    (
                        "kind",
                        match trace.kind {
                            TraceKind::Error => "Error",
                            TraceKind::Warning => "Warning",
                            TraceKind::InputIgnored => "InputIgnored",
                            _ => "Trace",
                        }
                        .into(),
                    ),
                    ("block", trace.block.as_str().into()),
                    ("lineNumber", trace.line_number.into()),
                    ("message", trace.message.as_str().into()),
                    ("laneId", trace.lane_id.as_str().into()),
                    ("laneName", trace.lane_name.as_str().into()),
                ]);
                ("diagnostic", diagnostic)
            }
            TurnDeliveryKind::ClockReset => (
                "clockReset",
                shape::clock_reset(&value.clock_reset_requests[index]),
            ),
        };
        Json::object([("kind", kind.into()), ("value", value)])
    });
    vdict! {
        "sessionId" => session.current_session_id(),
        "token" => &token(&session.current_presentation_token()),
        "status" => shape::status_name(session.status()),
        "deliveries" => &array(deliveries),
        "evaluationRequests" => &evaluations(&value.evaluation_requests),
    }
}

pub(crate) fn parse_token(value: &VarDictionary) -> Result<PresentationToken, String> {
    let session_id = value.get("sessionId").and_then(|value| string(&value).ok());
    let presentation_id = value
        .get("presentationId")
        .and_then(|value| value.try_to::<i64>().ok());
    match (session_id, presentation_id) {
        (Some(session_id), Some(presentation_id)) => Ok(PresentationToken {
            session_id: Some(session_id),
            presentation_id,
        }),
        _ => Err("Expected a token with String sessionId and integer presentationId.".into()),
    }
}

pub(crate) fn string(value: &Variant) -> Result<String, String> {
    if let Ok(value) = value.try_to::<GString>() {
        return Ok(value.to_string());
    }
    value
        .try_to::<StringName>()
        .map(|value| value.to_string())
        .map_err(|_| "Expected a string.".into())
}

pub(crate) fn clock_samples(values: &VarDictionary) -> Result<Vec<(String, Option<f64>)>, String> {
    values
        .iter_shared()
        .map(|(name, value)| {
            let name =
                string(&name).map_err(|_| "Clock source names must be strings.".to_owned())?;
            let sample = if value.is_nil() {
                None
            } else {
                Some(
                    value
                        .try_to::<f64>()
                        .or_else(|_| value.try_to::<i64>().map(|value| value as f64))
                        .map_err(|_| {
                            format!("Clock source '{name}' needs a numeric or null sample.")
                        })?,
                )
            };
            Ok((name, sample))
        })
        .collect()
}

pub(crate) fn answers(values: &VarDictionary) -> Result<Vec<(i64, bool)>, String> {
    values
        .iter_shared()
        .map(|(id, value)| {
            let id = id
                .try_to::<i64>()
                .ok()
                .or_else(|| string(&id).ok()?.parse().ok())
                .ok_or("Evaluation request IDs must be integers.")?;
            let value = value
                .try_to::<bool>()
                .map_err(|_| format!("Evaluation request {id} needs a Boolean answer."))?;
            Ok((id, value))
        })
        .collect()
}

pub(crate) fn lint_diagnostics(source: &str, declarations: &str) -> VarArray {
    let parsed = (!declarations.is_empty()).then(|| TagDeclarations::parse(declarations));
    let declarations = parsed
        .as_ref()
        .and_then(|parsed| parsed.declarations.as_ref());
    let mut diagnostics = ktory_core::lint(source, declarations);
    if let Some(parsed) = parsed {
        diagnostics.extend(parsed.errors);
    }
    array(diagnostics.iter().map(Diagnostic::dump))
}

pub(crate) fn lint_project(source: &str, files: &VarDictionary) -> VarDictionary {
    let files = files
        .iter_shared()
        .map(|(path, contents)| {
            let path = string(&path).map_err(|_| "Declaration paths must be strings.")?;
            let contents =
                string(&contents).map_err(|_| "Declaration contents must be JSON strings.")?;
            Ok((path, contents))
        })
        .collect::<Result<Vec<_>, &str>>();
    let files = match files {
        Ok(files) => files,
        Err(message) => return error(message),
    };
    let merged = TagDeclarations::merge(&files);
    let script = ktory_core::lint(source, merged.declarations.as_ref());
    vdict! {
        "scriptDiagnostics" => &array(script.iter().map(Diagnostic::dump)),
        "declarationDiagnostics" => &array(merged.diagnostics.iter().map(|entry| Json::object([
            ("path", entry.path.as_str().into()),
            ("diagnostic", entry.diagnostic.dump()),
        ]))),
    }
}
