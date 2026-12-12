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

fn validate(param: &Json, value: &Json, key: &str) -> Option<Json> {
    match (text(param, "type"), value) {
        ("boolean", Json::Bool(_)) => Some(value.clone()),
        ("number", Json::Number(_)) => {
            let n = numeric(value)?;
            (n.is_finite()
                && n >= param
                    .get("min")
                    .and_then(numeric)
                    .unwrap_or(f64::NEG_INFINITY)
                && n <= param.get("max").and_then(numeric).unwrap_or(f64::INFINITY))
            .then(|| value.clone())
        }
        ("string", Json::String(s)) if !s.trim().is_empty() => {
            if matches!(key, "id" | "track") {
                return Some(value.clone());
            }
            let s = s.to_ascii_lowercase();
            let hex = key == "color"
                && s.len() == 7
                && s.starts_with('#')
                && s[1..].bytes().all(|c| c.is_ascii_hexdigit());
            if let Some(allowed) = param.get("enum").and_then(Json::as_array) {
                if !hex && !allowed.iter().any(|item| item.as_str() == Some(&s)) {
                    return None;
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
