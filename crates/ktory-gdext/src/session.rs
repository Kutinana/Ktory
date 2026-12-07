use std::sync::atomic::{AtomicU64, Ordering};

use godot::prelude::*;
use ktory_core::{
    runtime::{
        OperationResult, PreparedScript, PresentationToken, Sequencer, SnapshotRestoreResult,
        TurnResult,
    },
    Script,
};

use crate::payload;

pub(crate) fn new_sequencer(source: &str) -> Result<Sequencer, String> {
    let script = PreparedScript::parse(source).map_err(|error| error.full_message())?;
    Ok(script.into_sequencer(next_namespace()?))
}

pub(crate) fn new_sequencer_from_script(script: Script) -> Result<Sequencer, String> {
    Ok(Sequencer::with_session_namespace(script, next_namespace()?))
}

fn next_namespace() -> Result<u64, String> {
    static NEXT_NAMESPACE: AtomicU64 = AtomicU64::new(1);
    NEXT_NAMESPACE
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
        .map_err(|_| "Session namespace limit reached.".into())
}

#[derive(GodotClass)]
#[class(base = RefCounted, init)]
struct KtorySession {
    sequencer: Option<Sequencer>,
}

#[godot_api]
impl KtorySession {
    #[func]
    fn start(
        &mut self,
        source: GString,
        #[opt(default = "")] entry: GString,
        #[opt(default = "")] primary: GString,
        #[opt(default = "")] secondary: GString,
    ) -> VarDictionary {
        self.sequencer = None;
        let mut sequencer = match new_sequencer(&source.to_string()) {
            Ok(sequencer) => sequencer,
            Err(error) => return payload::error(&error),
        };
        let result = sequencer.start(
            nonempty(&entry.to_string()),
            nonempty(&primary.to_string()),
            nonempty(&secondary.to_string()),
        );
        let reply = turn_reply(&sequencer, result, false);
        self.sequencer = Some(sequencer);
        reply
    }

    #[func]
    fn step(&mut self, token: VarDictionary) -> VarDictionary {
        self.with_input_token(token, Sequencer::step_with_token)
    }

    #[func]
    fn submit_choice(&mut self, option_id: GString, token: VarDictionary) -> VarDictionary {
        self.with_input_token(token, |sequencer, token| {
            sequencer.submit_choice_with_token(&option_id.to_string(), token)
        })
    }

    #[func]
    fn update_clocks(
        &mut self,
        delta: f64,
        source_positions: VarDictionary,
        #[opt(default = "")] session_id: GString,
    ) -> VarDictionary {
        let Some(sequencer) = self.sequencer.as_mut() else {
            return payload::error("No script is loaded.");
        };
        let session_id = session_id.to_string();
        let session_id = nonempty(&session_id)
            .unwrap_or_else(|| sequencer.current_session_id())
            .to_owned();
        let samples = match payload::clock_samples(&source_positions) {
            Ok(samples) => samples,
            Err(error) => return payload::error(&error),
        };
        let previous_status = sequencer.status();
        let result = sequencer.update_clocks(delta, Some(&samples), &session_id);
        // Keep Core time and external samples current for snapshots and later gate entries.
        // Most frame polls yield no story deliveries, so they skip projecting any state.
        turn_reply(sequencer, result, sequencer.status() == previous_status)
    }

    #[func]
    fn set_languages(
        &mut self,
        primary: GString,
        #[opt(default = "")] secondary: GString,
        #[opt(default = "")] session_id: GString,
    ) -> VarDictionary {
        self.operate(|sequencer| {
            let mut token = sequencer.current_presentation_token();
            if !session_id.is_empty() {
                token.session_id = Some(session_id.to_string());
            }
            sequencer.set_language_output_with_token(
                nonempty(&primary.to_string()),
                nonempty(&secondary.to_string()),
                &token,
            )
        })
    }

    #[func]
    fn provide_evaluations(
        &mut self,
        session_id: GString,
        answers: VarDictionary,
    ) -> VarDictionary {
        let answers = match payload::answers(&answers) {
            Ok(answers) => answers,
            Err(error) => return payload::error(&error),
        };
        self.operate(|sequencer| {
            sequencer.provide_evaluations(&session_id.to_string(), Some(&answers))
        })
    }

    #[func]
    fn save_snapshot(&self) -> VarDictionary {
        let Some(sequencer) = self.sequencer.as_ref() else {
            return payload::error("No script is loaded.");
        };
        snapshot_reply(sequencer)
    }

    #[func]
    fn load_snapshot(
        &mut self,
        snapshot: GString,
        #[opt(default = "")] source: GString,
        #[opt(default = "")] primary: GString,
        #[opt(default = "")] secondary: GString,
    ) -> VarDictionary {
        let snapshot = snapshot.to_string();
        if source.is_empty() {
            return match self.sequencer.as_mut() {
                Some(sequencer) => restore_reply(sequencer, &snapshot),
                None => payload::error(
                    "Supply a script source to load a snapshot into a fresh session.",
                ),
            };
        }
        let mut sequencer = match new_sequencer(&source.to_string()) {
            Ok(sequencer) => sequencer,
            Err(error) => return payload::error(&error),
        };
        if let Err(error) = sequencer.set_language_output(
            nonempty(&primary.to_string()),
            nonempty(&secondary.to_string()),
        ) {
            return payload::error(&error.error.message);
        }
        let reply = restore_reply(&mut sequencer, &snapshot);
        if !reply.contains_key("error") {
            self.sequencer = Some(sequencer);
        }
        reply
    }

    #[func]
    fn lint(&self, source: GString, #[opt(default = "")] declarations: GString) -> VarArray {
        payload::lint_diagnostics(&source.to_string(), &declarations.to_string())
    }
}

impl KtorySession {
    fn operate(
        &mut self,
        operation: impl FnOnce(&mut Sequencer) -> OperationResult,
    ) -> VarDictionary {
        let Some(sequencer) = self.sequencer.as_mut() else {
            return payload::error("No script is loaded.");
        };
        let result = operation(sequencer);
        turn_reply(sequencer, result, false)
    }

    fn with_input_token(
        &mut self,
        token: VarDictionary,
        operation: impl FnOnce(&mut Sequencer, &PresentationToken) -> OperationResult,
    ) -> VarDictionary {
        let token = if token.is_empty() {
            None
        } else {
            match payload::parse_token(&token) {
                Ok(token) => Some(token),
                Err(error) => return payload::error(&error),
            }
        };
        self.operate(|sequencer| {
            let token = token.unwrap_or_else(|| sequencer.current_presentation_token());
            operation(sequencer, &token)
        })
    }
}

fn nonempty(text: &str) -> Option<&str> {
    (!text.is_empty()).then_some(text)
}

fn turn_reply(sequencer: &Sequencer, result: OperationResult, skip_empty: bool) -> VarDictionary {
    match result {
        Ok(turn) if skip_empty && turn_is_empty(&turn) => VarDictionary::new(),
        Ok(turn) => payload::turn(sequencer, &turn),
        Err(error) => {
            let mut reply = payload::turn(sequencer, &error.turn);
            reply.set("error", error.error.message.as_str());
            reply
        }
    }
}

fn turn_is_empty(turn: &TurnResult) -> bool {
    turn.deliveries.is_empty() && turn.evaluation_requests.is_empty()
}

fn restore_reply(sequencer: &mut Sequencer, snapshot: &str) -> VarDictionary {
    match sequencer.restore_snapshot(snapshot) {
        Ok(restored) => restored_reply(sequencer, &restored),
        Err(error) => payload::error(&error.message),
    }
}

pub(crate) fn restored_reply(
    sequencer: &Sequencer,
    restored: &SnapshotRestoreResult,
) -> VarDictionary {
    let mut reply = payload::turn(sequencer, &restored.turn);
    reply.set("scriptChanged", restored.script_changed);
    reply
}

pub(crate) fn snapshot_reply(sequencer: &Sequencer) -> VarDictionary {
    match sequencer.export_snapshot() {
        Ok(snapshot) => vdict! { "snapshot" => snapshot.as_str() },
        Err(error) => payload::error(&error.message),
    }
}
