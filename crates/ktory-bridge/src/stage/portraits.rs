//! A speaker on a slot marks a persistent actor. Ordinary portraits have no
//! owner and are still recalculated for every text beat.
use super::*;

pub(super) struct Cast {
    pub slots: Json,
    pub exits: Json,
    pub animations: Vec<Json>,
}

fn remove(object: &mut Json, key: &str) {
    if let Json::Object(fields) = object {
        fields.retain(|(name, _)| name != key);
    }
}

impl Cast {
    pub fn new(mut slots: Json, reset: bool) -> Self {
        if reset {
            if let Json::Object(items) = &mut slots {
                items.retain(|(_, item)| !text(item, "speaker").is_empty());
                for (_, item) in items {
                    set(item, "expression", "".into());
                    remove(item, "expressionLine");
                }
            }
        }
        Self {
            slots,
            exits: Json::object([]),
            animations: Vec::new(),
        }
    }

    fn actor(&self, side: &str) -> &str {
        self.slots
            .get(side)
            .map_or("", |item| text(item, "speaker"))
    }

    fn find(&self, speaker: &str) -> Option<&'static str> {
        SIDES
            .into_iter()
            .find(|side| !speaker.is_empty() && self.actor(side) == speaker)
    }

    pub fn speaking_side(&self, speaker: Option<&str>, occupied: &[&'static str]) -> &'static str {
        let Some(id) = speaker else { return "" };
        if let Some(side) = self.find(id) {
            return side;
        }
        match occupied {
            [side] if self.actor(side).is_empty() => side,
            _ => "",
        }
    }

    fn show(&mut self, side: &str, item: Json, anim: Option<&Json>) {
        set(&mut self.slots, side, item);
        remove(&mut self.exits, side);
        animation::schedule(&mut self.animations, side, anim);
    }

    fn hide(&mut self, side: &str, fx: &Json) {
        set(&mut self.slots, side, Json::Null);
        set(&mut self.exits, side, Json::number(seconds(fx)));
        animation::schedule(&mut self.animations, side, fx.get("animation"));
    }

    pub fn apply(&mut self, fx: &Json, speaker: Option<&str>, accepts_portrait: bool) {
        let side = text(fx, "side");
        match text(fx, "name") {
            "portraitenter" => {
                let portrait = fx.get("portrait").expect("normalized portraitEnter");
                let side = text(portrait, "side");
                if let Some(old) = self.find(text(fx, "speaker")) {
                    self.show(old, Json::Null, None);
                }
                self.show(side, portrait.clone(), fx.get("animation"));
            }
            "portraitexit" => {
                let id = text(fx, "speaker");
                for slot in SIDES {
                    let actor = self.actor(slot);
                    if !actor.is_empty() && (id.is_empty() || actor == id) {
                        self.hide(slot, fx);
                    }
                }
            }
            "portraitclear" => {
                for slot in SIDES {
                    if side == "all" || side == slot {
                        self.hide(slot, fx);
                    }
                }
            }
            "portrait" if accepts_portrait && self.actor(side).is_empty() => {
                let id = text(fx, "id");
                // A moved or reclothed actor must not be duplicated in the
                // original slot by the speaker's implicit portrait.
                if speaker
                    .and_then(|s| self.find(s))
                    .and_then(|slot| self.slots.get(slot))
                    .is_some_and(|p| text(p, "id") == id || text(p, "defaultId") == id)
                {
                    return;
                }
                let mut item = fx.clone();
                set(&mut item, "expression", "".into());
                if id.eq_ignore_ascii_case("none") {
                    item = Json::Null;
                }
                self.show(side, item, None);
            }
            _ => (),
        }
    }
}
