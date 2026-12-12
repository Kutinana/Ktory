//! Optional, engine-independent target state for the two native Stage templates.
//! No textures, clocks, input, animation progress or sound players live here.
mod arguments;
use crate::StateJson;
use arguments::normalize;
use ktory_core::{
    ast::TagValue,
    json::Json,
    runtime::{StepType, StoryOutputKind, TextPayload, TurnDeliveryKind, TurnResult},
    Script,
};
use std::collections::BTreeMap;

const SIDES: [&str; 3] = ["left", "center", "right"];
fn text<'a>(j: &'a Json, key: &str) -> &'a str {
    j.get(key).and_then(Json::as_str).unwrap_or_default()
}
fn flag(j: &Json, key: &str) -> bool {
    j.get(key) == Some(&Json::Bool(true))
}
fn numeric(j: &Json) -> Option<f64> {
    if let Json::Number(n) = j {
        n.parse().ok()
    } else {
        None
    }
}
fn seconds(j: &Json) -> f64 {
    j.get("seconds").and_then(numeric).unwrap_or_default()
}
fn set(j: &mut Json, key: &str, value: Json) {
    if let Json::Object(fields) = j {
        if let Some((_, v)) = fields.iter_mut().find(|(k, _)| k == key) {
            *v = value;
        } else {
            fields.push((key.to_owned(), value));
        }
    }
}
fn transition(fx: &Json) -> f64 {
    match text(fx, "name") {
        "bg" | "bgclear" | "cg" | "cgclear" | "fadeout" | "fadein" => seconds(fx),
        _ => 0.0,
    }
}

/// Extend only Main's automatic delay. A locked transition also limits clicks.
pub fn timing(script: &Script, payload: &TextPayload) -> (f64, f64) {
    let shape = StateJson::new(script);
    let mut hold = 0.0_f64;
    let mut lock = 0.0;
    for id in &payload.tags {
        let tag = &script[*id];
        if tag.name.eq_ignore_ascii_case("skippable") {
            let arg = |name: &str| {
                tag.named_args
                    .iter()
                    .find(|(k, _)| k.eq_ignore_ascii_case(name))
                    .map(|(_, v)| v)
            };
            if arg("enabled") == Some(&TagValue::Bool(false)) {
                lock = arg("seconds")
                    .and_then(TagValue::number)
                    .unwrap_or(f64::MAX);
            }
        } else if !tag.duplicate_named_args.is_empty() {
            continue;
        } else if let Ok(Some(fx)) = normalize(&shape.tag(tag), payload.line_number) {
            hold = hold.max(transition(&fx));
        }
    }
    (hold, hold.min(lock))
}

pub fn standard_tag(name: &str) -> bool {
    arguments::definition(name).is_some()
}

fn empty_track(time: f64) -> Json {
    Json::object([
        ("id", "".into()),
        ("volume", 1u32.into()),
        ("loop", false.into()),
        ("paused", false.into()),
        ("seconds", Json::number(time)),
    ])
}

pub struct StageStateReducer {
    state: Json,
}

impl Default for StageStateReducer {
    fn default() -> Self {
        let state = Json::object([
            ("bg", Json::object([("id", "".into())])),
            ("cg", Json::object([("id", "".into())])),
            ("pan", Json::Null),
            ("portraits", Json::object([])),
            ("speakerSide", "".into()),
            (
                "camera",
                Json::object([
                    ("x", 50u32.into()),
                    ("y", 50u32.into()),
                    ("scale", 100u32.into()),
                ]),
            ),
            ("tint", Json::object([("opacity", 0u32.into())])),
            ("mask", Json::object([("opacity", 0u32.into())])),
            ("hidden", false.into()),
            ("uiSeconds", 0u32.into()),
            ("bgm", empty_track(0.0)),
            ("ambience", empty_track(0.0)),
        ]);
        Self { state }
    }
}

impl StageStateReducer {
    pub fn snapshot(&self) -> String {
        self.state.stringify()
    }

    /// The host stores just this persistent state alongside the Core snapshot.
    pub fn restore(json: &str) -> Result<Self, String> {
        let state = Json::parse(json).map_err(|e| e.to_string())?;
        let Json::Object(fields) = Self::default().state else {
            unreachable!()
        };
        for (k, default) in fields {
            if !matches!(
                (default, state.get(&k)),
                (Json::Object(_), Some(Json::Object(_)))
                    | (Json::Null, Some(Json::Object(_) | Json::Null))
                    | (Json::Bool(_), Some(Json::Bool(_)))
                    | (Json::Number(_), Some(Json::Number(_)))
                    | (Json::String(_), Some(Json::String(_)))
            ) {
                return Err(format!("Invalid stage state field {k}"));
            }
        }
        Ok(Self { state })
    }

    fn get(&self, k: &str) -> &Json {
        self.state.get(k).unwrap_or(&Json::Null)
    }
    fn put(&mut self, k: &str, v: Json) {
        set(&mut self.state, k, v);
    }

    fn beat(&mut self, kind: &str, speaker: bool, line: u32, tags: &[Json]) -> Json {
        let mut warnings = vec![];
        let mut shots = vec![];
        let mut hold = 0.0_f64;
        let mut exit = Json::object([]);
        let mut effects = vec![];
        for tag in tags {
            let location = tag.get("line").and_then(numeric).map_or(line, |v| v as u32);
            match normalize(tag, location) {
                Ok(Some(fx)) => effects.push(fx),
                Ok(None) => (),
                Err(why) => warnings.push(Json::object([
                    ("line", location.into()),
                    ("message", format!(".{}: {why}", text(tag, "name")).into()),
                ])),
            }
        }
        let dialogue = kind == "line";
        let directive = kind == "directive";
        let mut cast = self.get("portraits").clone();
        if dialogue || (directive && effects.iter().any(|fx| text(fx, "name") == "portrait")) {
            cast = Json::object([]);
            self.put("speakerSide", "".into());
        }
        if kind == "choice" && flag(&self.state, "hidden") {
            self.put("hidden", false.into());
            self.put("uiSeconds", Json::number(0.25));
        }
        for fx in &effects {
            let side = text(fx, "side");
            match text(fx, "name") {
                "portrait" if dialogue || directive => {
                    let mut item = fx.clone();
                    set(&mut item, "expression", "".into());
                    if text(fx, "id").eq_ignore_ascii_case("none") {
                        item = Json::Null;
                    }
                    set(&mut cast, side, item);
                    if let Json::Object(fields) = &mut exit {
                        fields.retain(|(slot, _)| slot != side);
                    }
                }
                "portraitclear" => {
                    for slot in SIDES {
                        if side == "all" || side == slot {
                            set(&mut cast, slot, Json::Null);
                            set(&mut exit, slot, Json::number(seconds(fx)));
                        }
                    }
                }
                _ => (),
            }
        }
        let occupied: Vec<_> = SIDES
            .into_iter()
            .filter(|side| matches!(cast.get(side), Some(Json::Object(_))))
            .collect();
        if dialogue && speaker && occupied.len() == 1 {
            self.put("speakerSide", occupied[0].into());
        }
        let mut current = text(&self.state, "speakerSide").to_owned();
        if !occupied.contains(&current.as_str()) {
            current.clear();
            self.put("speakerSide", "".into());
        }
        let changed = Json::Array(effects.iter().map(|fx| text(fx, "name").into()).collect());
        for mut fx in effects {
            let name = text(&fx, "name").to_owned();
            if directive {
                hold = hold.max(transition(&fx));
            }
            if text(&fx, "side") == "current" {
                set(&mut fx, "side", current.as_str().into());
            }
            let side = text(&fx, "side");
            let time = seconds(&fx);
            match name.as_str() {
                "bg" | "bgclear" | "cg" | "cgclear" => {
                    let key = &name[..2];
                    if key == "bg" {
                        self.put("pan", Json::Null);
                    }
                    if text(&fx, "id").is_empty() || text(&fx, "id").eq_ignore_ascii_case("none") {
                        set(&mut fx, "id", "".into());
                    }
                    if fx.get("transition").is_none() {
                        set(&mut fx, "transition", "fade".into());
                    }
                    self.put(key, fx);
                }
                "bgpan" if !text(self.get("bg"), "id").is_empty() => {
                    let stopped = text(&fx, "direction") == "none";
                    if stopped {
                        fx = self.get("pan").clone();
                        if fx == Json::Null {
                            fx = Json::object([("direction", "".into()), ("seconds", 0u32.into())]);
                        }
                    }
                    set(&mut fx, "stopped", stopped.into());
                    self.put("pan", fx);
                }
                "expression" if occupied.contains(&side) => {
                    let mut item = cast.get(side).unwrap().clone();
                    set(&mut item, "expression", text(&fx, "id").into());
                    set(&mut item, "expressionLine", fx.get("line").unwrap().clone());
                    set(&mut cast, side, item);
                }
                "portraitmotion" if occupied.contains(&side) => shots.push(fx),
                "shake" | "flash" | "playse" | "voice" => shots.push(fx),
                "camerazoom" => self.put("camera", fx),
                "tint" if text(&fx, "color") != "none" => self.put("tint", fx),
                "fadeout" => {
                    let cover = flag(&fx, "coverui");
                    set(&mut fx, "coverUI", cover.into());
                    set(&mut fx, "opacity", 1u32.into());
                    self.put("mask", fx);
                }
                "fadein" | "tint" => {
                    let key = if name == "tint" { "tint" } else { "mask" };
                    let mut layer = self.get(key).clone();
                    set(&mut layer, "opacity", 0u32.into());
                    set(&mut layer, "seconds", Json::number(time));
                    self.put(key, layer);
                }
                "hideui" | "showui" => {
                    self.put("hidden", (name == "hideui").into());
                    self.put("uiSeconds", Json::number(time));
                }
                "playbgm" | "playambience" => {
                    let track = text(&fx, "track").to_owned();
                    if name == "playbgm" {
                        let fade = if text(self.get("bgm"), "id") == track {
                            0.0
                        } else {
                            0.3
                        };
                        set(&mut fx, "seconds", Json::number(fade));
                    } else {
                        set(&mut fx, "loop", true.into());
                    }
                    set(&mut fx, "paused", false.into());
                    set(&mut fx, "id", track.into());
                    self.put(&name[4..], fx);
                }
                "pausebgm" | "setbgmvolume" if !text(self.get("bgm"), "id").is_empty() => {
                    let mut track = self.get("bgm").clone();
                    if name == "pausebgm" {
                        set(&mut track, "paused", true.into());
                    } else {
                        set(&mut track, "volume", fx.get("volume").unwrap().clone());
                        set(&mut track, "seconds", Json::number(time));
                    }
                    self.put("bgm", track);
                }
                "stopbgm" | "stopambience" => self.put(&name[4..], empty_track(time)),
                _ => (),
            }
        }
        self.put("portraits", cast);
        Json::object([
            ("state", self.state.clone()),
            (
                "exitSeconds",
                Json::Array(
                    SIDES
                        .iter()
                        .map(|s| Json::number(exit.get(s).and_then(numeric).unwrap_or(0.25)))
                        .collect(),
                ),
            ),
            ("portraitExit", exit),
            ("kind", kind.into()),
            ("changed", changed),
            ("shots", Json::Array(shots)),
            ("hold", Json::number(hold)),
            ("warnings", Json::Array(warnings)),
        ])
    }

    /// Match actual dispatches to their next output by lane and tag ID, never by
    /// source line alone. A selected option, conditional, or pre-await dispatch
    /// may have no output. A refresh/restore never implies a new dispatch.
    pub fn frames(&mut self, script: &Script, turn: &TurnResult) -> BTreeMap<usize, Json> {
        let mut batches = BTreeMap::<usize, Vec<Json>>::new();
        let mut next = BTreeMap::new();
        let shape = StateJson::new(script);
        for (i, d) in turn.deliveries.iter().enumerate().rev() {
            match d.kind {
                TurnDeliveryKind::Output => {
                    let out = &turn.outputs[d.index];
                    if out.kind != StoryOutputKind::Content {
                        continue;
                    }
                    let ids = out
                        .payload
                        .as_ref()
                        .map(|p| &p.tags)
                        .or_else(|| out.choice.as_ref().map(|c| &c.tags));
                    next.insert(&out.track_id, (i, ids));
                    if out.is_main {
                        batches.entry(i).or_default();
                    }
                }
                TurnDeliveryKind::LaneTags => {
                    let dispatch = &turn.lane_tag_dispatches[d.index];
                    let target = match next.get(&dispatch.lane_id) {
                        Some((idx, Some(ids)))
                            if dispatch.tags.first().is_some_and(|id| ids.contains(id)) =>
                        {
                            *idx
                        }
                        _ => i,
                    };
                    for id in dispatch.tags.iter().rev() {
                        let tag = &script[*id];
                        if !standard_tag(&tag.name) {
                            continue;
                        }
                        let mut json = shape.tag(tag);
                        if let Some(key) = tag.duplicate_named_args.first() {
                            set(&mut json, "duplicate", key.as_str().into());
                        }
                        let line = tag.source_range.0;
                        set(
                            &mut json,
                            "line",
                            if line > 0 { line } else { dispatch.line_number }.into(),
                        );
                        batches.entry(target).or_default().push(json);
                    }
                }
                _ => (),
            }
        }
        batches
            .into_iter()
            .map(|(i, mut tags)| {
                tags.reverse();
                let d = &turn.deliveries[i];
                let (kind, speaker, line) = if d.kind == TurnDeliveryKind::Output {
                    let out = &turn.outputs[d.index];
                    if !out.is_main {
                        ("aux", false, 0)
                    } else if let Some(p) = &out.payload {
                        (
                            if p.step_type == StepType::Directive {
                                "directive"
                            } else {
                                "line"
                            },
                            p.speaker_id.is_some(),
                            p.line_number,
                        )
                    } else {
                        ("choice", false, 0)
                    }
                } else {
                    (
                        "dispatch",
                        false,
                        turn.lane_tag_dispatches[d.index].line_number,
                    )
                };
                (i, self.beat(kind, speaker, line, &tags))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
