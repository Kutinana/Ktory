//! Use the web player's machine-readable v1 parameter table verbatim.
use super::*;
use std::sync::OnceLock;

pub(super) fn definition(name: &str) -> Option<&'static Json> {
    static TAGS: OnceLock<Json> = OnceLock::new();
    TAGS.get_or_init(|| {
        Json::parse(include_str!(
            "../../../../packages/ktory-web-player/standard_tags.json"
        ))
        .unwrap()
    })
    .as_array()?
    .iter()
    .find(|d| text(d, "name").eq_ignore_ascii_case(name))
}

pub(super) fn validate(param: &Json, value: &Json, key: &str) -> Option<Json> {
    match (text(param, "type"), value) {
        ("boolean", Json::Bool(_)) => Some(value.clone()),
        ("number", Json::Number(_)) => {
            let n = numeric(value)?;
            (n.is_finite()
                && n > param
                    .get("exclusiveMin")
                    .and_then(numeric)
                    .unwrap_or(f64::NEG_INFINITY)
                && n >= param
                    .get("min")
                    .and_then(numeric)
                    .unwrap_or(f64::NEG_INFINITY)
                && n <= param.get("max").and_then(numeric).unwrap_or(f64::INFINITY))
            .then(|| value.clone())
        }
        ("string", Json::String(s)) if !s.trim().is_empty() => {
            if matches!(key, "id" | "track" | "speaker") {
                return Some(value.clone());
            }
            let s = s.to_ascii_lowercase();
            let hex = key == "color"
                && s.len() == 7
                && s.starts_with('#')
                && s[1..].bytes().all(|c| c.is_ascii_hexdigit());
            if let Some(allowed) = param.get("enum").and_then(Json::as_array) {
                if !hex {
                    return allowed
                        .iter()
                        .find(|value| {
                            value
                                .as_str()
                                .is_some_and(|name| name.eq_ignore_ascii_case(&s))
                        })
                        .cloned();
                }
            }
            Some(s.into())
        }
        _ => None,
    }
}

pub(super) fn normalize(tag: &Json, line: u32) -> Result<Option<Json>, String> {
    let name = text(tag, "name").to_ascii_lowercase();
    let Some(def) = definition(&name) else {
        return Ok(None);
    };
    if let Some(key) = tag.get("duplicate").and_then(Json::as_str) {
        return Err(format!("repeated argument {key}"));
    }
    let params = def
        .get("params")
        .and_then(Json::as_array)
        .unwrap_or_default();
    let mut input = BTreeMap::new();
    let mut positional = params.iter().filter(|p| flag(p, "positional"));
    for arg in tag
        .get("positionalArgs")
        .and_then(Json::as_array)
        .unwrap_or_default()
    {
        let param = positional.next().ok_or("too many positional arguments")?;
        input.insert(text(param, "name").to_ascii_lowercase(), arg);
    }
    if let Some(Json::Object(named)) = tag.get("namedArgs") {
        for (k, v) in named {
            if input.insert(k.to_ascii_lowercase(), v).is_some() {
                return Err(format!("repeated argument {k}"));
            }
        }
    }
    let mut fx = Json::object([("name", name.as_str().into()), ("line", line.into())]);
    let explicit_seconds = input.contains_key("seconds");
    for param in params {
        let key = text(param, "name").to_ascii_lowercase();
        let value = input.remove(&key).or_else(|| param.get("default"));
        if key == "animation" {
            if value.is_none() && matches!(name.as_str(), "showui" | "hideui") {
                continue;
            }
            if explicit_seconds {
                return Err("specify seconds inside the animation preset".into());
            }
            let anim = animation::preset(&name, value)?;
            set(&mut fx, "animation", anim);
            continue;
        }
        if key == "from" && text(&fx, "transition") != "wipe" {
            continue;
        }
        if value.is_none() && !flag(param, "required") {
            continue;
        }
        let parsed = value
            .and_then(|v| validate(param, v, &key))
            .ok_or_else(|| format!("invalid or missing {key}"))?;
        set(&mut fx, &key, parsed);
    }
    if let Some(key) = input.keys().next() {
        return Err(format!("unknown argument {key}"));
    }
    if name == "portraitenter" {
        let portrait = entrance_portrait(tag, &fx, line)?;
        set(&mut fx, "portrait", portrait);
    }
    if let Some(duration) = fx.get("animation").and_then(|a| a.get("seconds")).cloned() {
        set(&mut fx, "seconds", duration);
    }
    if name == "bg" && !explicit_seconds {
        let seconds = if text(&fx, "transition") == "fade" {
            0.5
        } else {
            1.0
        };
        set(&mut fx, "seconds", Json::number(seconds));
    }
    if name == "cg" && text(&fx, "id").eq_ignore_ascii_case("none") {
        set(&mut fx, "transition", "fade".into());
        if !explicit_seconds {
            set(&mut fx, "seconds", Json::number(0.5));
        }
    }
    if let Some(color) = fx.get("color").and_then(Json::as_str) {
        let rgb = match color {
            "night" => "#162347",
            "sunset" => "#C85A28",
            "sepia" => "#704214",
            "dim" | "black" => "#000000",
            "white" => "#FFFFFF",
            "red" => "#D93838",
            other => other,
        }
        .to_owned();
        set(&mut fx, "color", rgb.into());
    }
    Ok(Some(fx))
}

// Read the speaker's default without dispatching it or any sibling tags.
// Reuse the ordinary portrait validator so positioning and flip stay identical.
fn entrance_portrait(tag: &Json, fx: &Json, line: u32) -> Result<Json, String> {
    let default;
    let raw = match tag.get("speakerPortrait") {
        Some(raw) if text(raw, "name").eq_ignore_ascii_case("portrait") => raw,
        _ => {
            let id = fx.get("id").ok_or("missing id and speaker portrait")?;
            default = Json::object([
                ("name", "portrait".into()),
                ("positionalArgs", Json::Array(vec![id.clone()])),
            ]);
            &default
        }
    };
    let mut portrait = normalize(raw, line)?.ok_or("invalid speaker portrait")?;
    if let Some(id) = fx.get("id") {
        let old = text(&portrait, "id").to_owned();
        if Some(old.as_str()) != id.as_str() {
            set(&mut portrait, "defaultId", old.into());
        }
        set(&mut portrait, "id", id.clone());
    }
    if text(&portrait, "id").eq_ignore_ascii_case("none") {
        return Err("portraitEnter requires a visible portrait id".into());
    }
    if let Some(side) = fx.get("side") {
        set(&mut portrait, "side", side.clone());
    }
    let anim = fx.get("animation").ok_or("missing animation")?;
    let scale = portrait.get("scale").and_then(numeric).unwrap_or(100.0)
        * animation::endpoint(anim, "scale");
    if !scale.is_finite() {
        return Err("animation produces a non-finite scale".into());
    }
    set(&mut portrait, "scale", Json::number(scale));
    set(
        &mut portrait,
        "opacity",
        Json::number(animation::endpoint(anim, "fade")),
    );
    set(&mut portrait, "speaker", text(fx, "speaker").into());
    let expression = text(tag, "speakerExpression");
    if !expression.is_empty() {
        set(&mut portrait, "defaultExpression", expression.into());
    }
    set(&mut portrait, "expression", expression.into());
    Ok(portrait)
}
