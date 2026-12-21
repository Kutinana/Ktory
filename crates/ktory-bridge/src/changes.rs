use super::{array, auto_policy, clock, clock_gate, evaluation, optional, status_name, StateJson};
use ktory_core::{json::Json, Sequencer};

/// Cursor for one ordered consumer. Full observations remain available through
/// each host's existing API. Slots retain the ordering of the core projection.
#[derive(Default)]
pub struct StateChanges {
    revision: u32,
    session: String,
    visited: usize,
    fields: Vec<Json>,
    invalid: bool,
}

impl StateChanges {
    pub fn revision(&self) -> u32 {
        self.revision
    }

    pub fn needs_reset(&self, seq: &Sequencer, expected: Option<u32>) -> bool {
        self.invalid
            || self.revision == 0
            || self.revision == u32::MAX
            || self.session != seq.current_session_id()
            || self.visited > seq.visited_item_ids().len()
            || expected != Some(self.revision)
    }

    pub fn project(
        &mut self,
        seq: &mut Sequencer,
        reset: bool,
        reader: bool,
    ) -> Result<Json, String> {
        // An error after draining dirty slots requires the next observation to resynchronize.
        self.invalid = true;
        let updates = seq.take_retained_updates(reset);
        let shape = StateJson::new(seq.script());
        let main = seq.get_lane_presentation("root");
        let mut fields = vec![
            ("status", status_name(seq.status()).into()),
            ("sessionId", seq.current_session_id().into()),
            ("presentationId", seq.current_presentation_id().into()),
            (
                "payload",
                optional(seq.current_payload(), |v| shape.payload(v)),
            ),
            (
                "choice",
                optional(seq.current_choice(), |v| shape.choice(v)),
            ),
            (
                "main",
                optional(main.as_ref(), |v| {
                    Json::Object(StateJson::presentation_fields(v))
                }),
            ),
            (
                "requestedLanguage",
                optional(seq.requested_language(), Json::from),
            ),
            (
                "defaultLanguage",
                optional(seq.default_language(), Json::from),
            ),
            (
                "secondaryLanguage",
                optional(seq.secondary_language(), Json::from),
            ),
            (
                "evaluationRequests",
                array(seq.get_pending_evaluations(), evaluation),
            ),
        ];
        if reader {
            fields.extend([
                (
                    "pendingClockGates",
                    array(&seq.get_pending_clock_gates(), clock_gate),
                ),
                ("clocks", array(&seq.get_clocks(), clock)),
                ("callStackDepth", seq.call_stack_depth().into()),
                (
                    "autoPolicy",
                    optional(seq.active_auto_policy(), auto_policy),
                ),
            ]);
        }
        let slots = updates
            .iter()
            .map(|(slot, value)| {
                let value = optional(value.as_ref(), |v| {
                    if main.as_ref().is_some_and(|m| m.token == v.token) {
                        Json::Bool(true)
                    } else {
                        shape.presentation(v)
                    }
                });
                Json::Array(vec![(*slot).into(), value])
            })
            .collect();
        let visited = seq.visited_item_ids();
        let append_from = if reset { 0 } else { self.visited };
        let appended = array(&visited[append_from..], |id| id.as_str().into());
        shape.finish(Json::Null)?;
        if reset {
            self.fields.clear();
            self.session = seq.current_session_id().into();
        }
        let mut changed = Vec::new();
        for (i, (key, value)) in fields.into_iter().enumerate() {
            if let Some(old) = self.fields.get_mut(i) {
                if *old == value {
                    continue;
                }
                *old = value.clone();
            } else {
                self.fields.push(value.clone());
            }
            changed.push((key.into(), value));
        }
        self.visited = visited.len();
        self.revision = self.revision.checked_add(1).unwrap_or(1);
        self.invalid = false;
        Ok(Json::object([
            ("revision", self.revision.into()),
            ("reset", reset.into()),
            ("fields", Json::Object(changed)),
            ("visitedAdded", appended),
            ("slots", Json::Array(slots)),
        ]))
    }
}
