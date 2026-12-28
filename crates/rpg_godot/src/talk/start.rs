//! How a conversation begins, with or without numbers from the game.

use super::DialogueRunner;
use crate::content::{current, fail};
use dialogue_core::{GivenError, Input, MAX_GIVEN, Session};
use godot::prelude::*;

impl DialogueRunner {
    /// Starts the dialogue `name` with `numbers` in the slots 0 onwards; on a refusal nothing
    /// changes.
    pub(super) fn begin(&mut self, name: &str, numbers: &[i64]) -> bool {
        let Some(content) = current(&self.content) else {
            fail(&["RPG: the runner is not ready, or no content is installed."]);
            return false;
        };
        if self.actions.is_lent() || self.is_running() {
            return false;
        }
        let Some(talk) = content.talks.iter().find(|talk| talk.name == name) else {
            fail(&["RPG: no dialogue is named ", name]);
            return false;
        };
        let Some(memory) = self.memory.as_ref() else {
            fail(&["RPG: the runner is not ready, or no content is installed."]);
            return false;
        };
        let library = content.scripts.as_ref();
        let mut session = match Session::with_numbers(library, memory, talk.id, talk.entry, numbers)
        {
            Ok(session) => session,
            Err(error) => {
                refused(name, error);
                return false;
            }
        };
        // Role 0 is the entity of this runner.
        session.set_actor(0, dialogue_core::ActorId(0));
        self.session = Some(session);
        self.feed(Input::Continue)
    }
}

fn refused(name: &str, error: GivenError) {
    let why = match error {
        GivenError::TooMany => ["it takes at most ", &MAX_GIVEN.to_string(), " numbers"].concat(),
        GivenError::Typed(slot) => [
            "it keeps typed text in slot ",
            &slot.to_string(),
            ", which was given a number",
        ]
        .concat(),
        GivenError::Unknown(_) => String::from("its numbered slots cannot be checked"),
    };
    fail(&["RPG: the dialogue ", name, " was not started: ", &why, "."]);
}

#[godot_api(secondary)]
impl DialogueRunner {
    /// Starts a dialogue with numbers in its slots 0 onwards, which the first branch and line
    /// see. False, with nothing changed, as `start_dialogue` refuses, and also with more than
    /// ten numbers or when one falls on a slot the player types into.
    #[func]
    pub fn start_dialogue_with(&mut self, name: StringName, numbers: PackedInt64Array) -> bool {
        self.begin(&name.to_string(), numbers.as_slice())
    }
}
