//! A preset describes a transition, never its progress. Keep only its target
//! values in the stage snapshot, and send the transition on the live frame.
use super::*;

use std::sync::OnceLock;

fn presets() -> &'static Json {
    static PRESETS: OnceLock<Json> = OnceLock::new();
    PRESETS.get_or_init(|| {
        Json::parse(include_str!(
            "../../../../docs/ktory.stage.v1.animations.json"
        ))
        .unwrap()
    })
}

/// All consumers, including the UI, use the same preset-specific validation.
pub(super) fn preset(tag: &str, value: Option<&Json>) -> Result<Json, String> {
    let entering = matches!(tag, "portraitenter" | "showui");
    let mut args = BTreeMap::new();
    let raw_name = match value {
        None => "fade",
        Some(Json::String(name)) => name,
        Some(object @ Json::Object(_)) => {
            if object
                .get("positionalArgs")
                .and_then(Json::as_array)
                .is_some_and(|a| !a.is_empty())
            {
                return Err("animation only takes named arguments".into());
            }
            if let Some(Json::Object(fields)) = object.get("namedArgs") {
                for (name, v) in fields {
                    if args.insert(name.to_ascii_lowercase(), v).is_some() {
                        return Err(format!("repeated animation.{name}"));
                    }
                }
            }
            text(object, "name")
        }
        _ => return Err("expected an animation preset".into()),
    };
    if raw_name.trim().is_empty() {
        return Err("empty animation name".into());
    }
    let lower = raw_name.to_ascii_lowercase();
    let mut anim = Json::object([("entering", entering.into())]);
    let name = if presets().get(&lower).is_some() {
        lower.as_str()
    } else {
        // A custom renderer may recognize the original, case-sensitive
        // name and its arguments. Supply a complete fallback either way.
        let custom = match value {
            Some(object @ Json::Object(_)) => object.clone(),
            _ => Json::object([
                ("name", raw_name.into()),
                ("positionalArgs", Json::Array(vec![])),
                ("namedArgs", Json::object([])),
            ]),
        };
        set(&mut anim, "custom", custom);
        args.clear();
        "fade"
    };
    set(&mut anim, "name", name.into());
    if name == "instant" {
        set(&mut anim, "seconds", 0u32.into());
    } else {
        let duration = if tag == "portraitenter" { 0.3 } else { 0.25 };
        set(&mut anim, "seconds", Json::number(duration));
        set(&mut anim, "easing", "easeInOut".into());
    }
    match name {
        "fade" | "scale" => {
            let inactive = if name == "fade" { 0.0 } else { 0.9 };
            set(
                &mut anim,
                "from",
                Json::number(if entering { inactive } else { 1.0 }),
            );
            set(
                &mut anim,
                "to",
                Json::number(if entering { 1.0 } else { inactive }),
            );
        }
        "slide" | "jump" => {
            set(&mut anim, "direction", "bottom".into());
            if name == "jump" {
                set(&mut anim, "height", Json::number(0.04));
            }
        }
        _ => (),
    }
    let phase = if entering { "enter" } else { "exit" };
    let params = presets()
        .get(name)
        .and_then(|p| p.get("params"))
        .and_then(Json::as_array)
        .expect("known animation preset schema");
    for param in params {
        let key = text(param, "name");
        let Some(value) = args.remove(key) else {
            continue;
        };
        let field = match text(param, "phase") {
            "" => key,
            p if p == phase => "direction",
            _ => return Err(format!("animation.{key} is not valid on {phase}")),
        };
        let parsed = arguments::validate(param, value, key)
            .ok_or_else(|| format!("invalid animation.{key} for {name}"))?;
        set(&mut anim, field, parsed);
    }
    if let Some(key) = args.keys().next() {
        return Err(format!("unknown animation.{key} for {name}"));
    }
    Ok(anim)
}

pub(super) fn endpoint(anim: &Json, kind: &str) -> f64 {
    if text(anim, "name") == kind {
        anim.get("to").and_then(numeric).unwrap_or(1.0)
    } else {
        1.0
    }
}

/// Later changes to the same target supersede earlier transitions in a frame.
pub(super) fn schedule(animations: &mut Vec<Json>, target: &str, preset: Option<&Json>) {
    animations.retain(|anim| text(anim, "target") != target);
    if let Some(anim) = preset {
        let mut item = anim.clone();
        set(&mut item, "target", target.into());
        animations.push(item);
    }
}
