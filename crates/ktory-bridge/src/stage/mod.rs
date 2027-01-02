//! Optional, engine-independent target state for the two native Stage templates.
//! No textures, clocks, input, animation progress or sound players live here.
mod animation;
mod arguments;
mod portraits;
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
            ("activeSpeaker", "".into()),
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
        let mut state = Json::parse(json).map_err(|e| e.to_string())?;
        // Pre-D27 saves only recorded a position. Recover a known resident,
        // never reinterpret a slot name as an actor.
        if state.get("activeSpeaker").is_none() {
            if let Some(side) = state.get("speakerSide").and_then(Json::as_str) {
                let speaker = state
                    .get("portraits")
                    .and_then(|p| p.get(side))
                    .map(|p| text(p, "speaker"))
                    .unwrap_or_default()
                    .to_owned();
                set(&mut state, "activeSpeaker", speaker.into());
            }
        }
        portraits::remove(&mut state, "speakerSide");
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

    fn reset_ui(&mut self, anim: Option<&Json>) {
        if anim.is_some()
            || self.state.get("uiOpacity").is_some()
            || self.state.get("uiScale").is_some()
        {
            let anim = anim.unwrap_or(&Json::Null);
            self.put("uiOpacity", Json::number(animation::endpoint(anim, "fade")));
            self.put("uiScale", Json::number(animation::endpoint(anim, "scale")));
        }
    }

    fn beat(
        &mut self,
        kind: &str,
        speaker: Option<&str>,
        line: u32,
        tags: &[Json],
        continuing: bool,
    ) -> Json {
        let mut warnings = vec![];
        let mut shots = vec![];
        let mut hold = 0.0_f64;
        let dialogue = kind == "line";
        let directive = kind == "directive";
        let mut effects = vec![];
        for tag in tags {
            let location = tag.get("line").and_then(numeric).map_or(line, |v| v as u32);
            let warning = |why: String| {
                Json::object([
                    ("line", location.into()),
                    ("message", format!(".{}: {why}", text(tag, "name")).into()),
                ])
            };
            match normalize(tag, location) {
                Ok(Some(fx)) => {
                    if !directive && matches!(text(&fx, "name"), "portraitenter" | "portraitexit") {
                        warnings.push(warning("requires a Main directive".into()));
                        continue;
                    }
                    if let Some(custom) = fx.get("animation").and_then(|a| a.get("custom")) {
                        let name = text(custom, "name");
                        let mut notice = warning(format!(
                            "unknown animation {name}, using fade unless handled by the host"
                        ));
                        set(&mut notice, "customAnimation", name.into());
                        warnings.push(notice);
                    }
                    effects.push(fx)
                }
                Ok(None) => (),
                Err(why) => warnings.push(warning(why)),
            }
        }
        let reset = !continuing
            && (dialogue || (directive && effects.iter().any(|fx| text(fx, "name") == "portrait")));
        let mut cast = portraits::Cast::new(self.get("portraits").clone(), reset);
        if kind == "choice" && flag(&self.state, "hidden") {
            self.put("hidden", false.into());
            self.put("uiSeconds", Json::number(0.25));
            self.reset_ui(None);
        }
        for fx in &effects {
            cast.apply(fx, speaker, dialogue || directive);
        }
        if dialogue {
            let id = speaker.unwrap_or_default();
            self.put("activeSpeaker", id.into());
            if !continuing {
                cast.reset_speaker(id);
            }
        } else if directive || kind == "choice" {
            self.put("activeSpeaker", "".into());
        }
        let changed = Json::Array(effects.iter().map(|fx| text(fx, "name").into()).collect());
        for mut fx in effects {
            let name = text(&fx, "name").to_owned();
            if directive {
                hold = hold.max(transition(&fx));
            }
            if matches!(name.as_str(), "expression" | "portraitmotion") {
                let id = fx
                    .get("speaker")
                    .and_then(Json::as_str)
                    .or(speaker)
                    .unwrap_or_default();
                let Some(side) = cast.target(id, speaker) else {
                    let reason = if id.is_empty() {
                        "no current speaker; specify speaker".to_string()
                    } else {
                        format!("no portrait for speaker '{id}'")
                    };
                    warnings.push(Json::object([
                        ("line", fx.get("line").unwrap().clone()),
                        ("message", format!(".{name}: {reason}").into()),
                    ]));
                    continue;
                };
                let actor = id.to_owned();
                set(&mut fx, "speaker", actor.into());
                set(&mut fx, "side", side.into());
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
                "expression" => {
                    let mut item = cast.slots.get(side).unwrap().clone();
                    set(&mut item, "expression", text(&fx, "id").into());
                    set(&mut item, "expressionLine", fx.get("line").unwrap().clone());
                    set(&mut cast.slots, side, item);
                }
                "portraitmotion" => shots.push(fx),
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
                    if name == "showui" {
                        self.reset_ui(fx.get("animation"));
                    }
                    animation::schedule(&mut cast.animations, "ui", fx.get("animation"));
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
        let portraits::Cast {
            slots,
            exits: exit,
            animations,
        } = cast;
        self.put("portraits", slots);
        let mut frame = Json::object([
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
            ("kind", if continuing { "dispatch" } else { kind }.into()),
            ("changed", changed),
            ("shots", Json::Array(shots)),
            ("hold", Json::number(hold)),
            ("warnings", Json::Array(warnings)),
        ]);
        if !animations.is_empty() {
            set(&mut frame, "animations", Json::Array(animations));
        }
        frame
    }

    pub fn frames(&mut self, script: &Script, turn: &TurnResult) -> BTreeMap<usize, Json> {
        let mut batches = Vec::new();
        let shape = StateJson::new(script);
        for (i, d, groups) in crate::delivery_groups_rev(turn) {
            let mut tags = Vec::new();
            for dispatch in groups {
                for &id in &dispatch.tags {
                    let tag = &script[id];
                    if !standard_tag(&tag.name) {
                        continue;
                    }
                    let mut json = shape.tag_by_id(id);
                    let line = tag.source_range.0;
                    set(
                        &mut json,
                        "line",
                        if line > 0 { line } else { dispatch.line_number }.into(),
                    );
                    tags.push(json);
                }
            }
            if !tags.is_empty()
                || (d.kind == TurnDeliveryKind::Output
                    && turn.outputs[d.index].kind == StoryOutputKind::Content
                    && turn.outputs[d.index].is_main)
            {
                batches.push((i, d, tags));
            }
        }
        let mut main = None;
        batches
            .into_iter()
            .rev()
            .map(|(i, d, tags)| {
                let mut continuing = false;
                let (kind, speaker, line) = if d.kind == TurnDeliveryKind::Output {
                    let out = &turn.outputs[d.index];
                    if !out.is_main {
                        ("aux", None, 0)
                    } else if let Some(p) = &out.payload {
                        // A directive resets the cast at its first portrait, which
                        // may be in a later group after a clock reset.
                        continuing = main == Some(d.index);
                        if p.step_type == StepType::Text
                            || tags
                                .iter()
                                .any(|t| text(t, "name").eq_ignore_ascii_case("portrait"))
                        {
                            main = Some(d.index);
                        }
                        (
                            if p.step_type == StepType::Directive {
                                "directive"
                            } else {
                                "line"
                            },
                            p.speaker_id.as_deref(),
                            p.line_number,
                        )
                    } else {
                        ("choice", None, 0)
                    }
                } else {
                    (
                        "dispatch",
                        None,
                        turn.lane_tag_dispatches[d.index].line_number,
                    )
                };
                (i, self.beat(kind, speaker, line, &tags, continuing))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests;
