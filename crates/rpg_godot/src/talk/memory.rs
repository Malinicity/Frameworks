//! What a conversation remembers: its numbers, where it has been, and its saved form.
//!
//! While the actions of a call run, the session waits for them: nothing here is
//! written or saved until they are over.

use super::DialogueRunner;
use crate::content::{Content, current, fail, warn, whole, why};
use dialogue_core::{Flow, Memory, Session, StateId, Value, VarId};
use godot::prelude::*;

/// A new memory of the game's dialogues, with what a saved record calls each of them.
pub(super) fn of(content: &Content) -> Memory {
    let mut memory = Memory::new(content.memory_vars, &content.memory_shape)
        .with_schema(content.memory_schema)
        .with_moved(content.scripts.moved());
    for talk in &content.talks {
        let points = content.scripts.points(talk.id);
        match memory.clone().with_dialogue(talk.id, talk.name, points) {
            Ok(named) => memory = named,
            Err(_) => fail(&[
                "RPG: what is seen of ",
                talk.name,
                " cannot be saved: its name or its points are not usable.",
            ]),
        }
    }
    memory
}

#[godot_api(secondary)]
impl DialogueRunner {
    #[func]
    pub fn get_session_int(&self, slot: i64) -> i64 {
        let (Some(session), Some(memory), Ok(slot)) = (
            self.session.as_ref(),
            self.memory.as_ref(),
            u8::try_from(slot),
        ) else {
            return 0;
        };
        match session.get(memory, VarId::Session(slot)) {
            Ok(Value::Int(number)) => number,
            _ => 0,
        }
    }

    /// Keeps a number for the session; a slot nobody used becomes a number, one a
    /// dialogue declared as text refuses it.
    #[func]
    pub fn set_session_int(&mut self, slot: i64, value: i64) -> bool {
        if self.actions.is_lent() {
            return false;
        }
        let (Some(session), Some(memory), Ok(slot)) = (
            self.session.as_mut(),
            self.memory.as_mut(),
            u8::try_from(slot),
        ) else {
            return false;
        };
        session
            .declare(slot, Value::Int(0))
            .and_then(|()| session.set(memory, VarId::Session(slot), Value::Int(value)))
            .is_ok()
    }

    /// A number the player carries between conversations.
    #[func]
    pub fn get_saved_int(&self, var: i64) -> i64 {
        let Some(memory) = self.memory.as_ref() else {
            return 0;
        };
        match u16::try_from(var).ok().map(|var| memory.get(var)) {
            Some(Ok(Value::Int(number))) => number,
            _ => 0,
        }
    }

    #[func]
    pub fn set_saved_int(&mut self, var: i64, value: i64) -> bool {
        if self.actions.is_lent() {
            return false;
        }
        let (Some(memory), Ok(var)) = (self.memory.as_mut(), u16::try_from(var)) else {
            return false;
        };
        memory.declare(var, Value::Int(0)).is_ok() && memory.set(var, Value::Int(value)).is_ok()
    }

    /// The seed the random ways of the dialogues are drawn from: the same seed and visits give
    /// the same ways. The memory keeps it, so a game sets it once for a new game and not after
    /// loading. False while the conversation waits for its actions.
    #[func]
    pub fn set_dialogue_seed(&mut self, seed: i64) -> bool {
        if self.actions.is_lent() {
            return false;
        }
        let Some(memory) = self.memory.as_mut() else {
            return false;
        };
        memory.set_seed(seed.cast_unsigned());
        true
    }

    #[func]
    pub fn get_dialogue_seed(&self) -> i64 {
        self.memory
            .as_ref()
            .map_or(0, |memory| memory.seed().cast_signed())
    }

    /// Whether a beat of a dialogue, numbered as its editor shows it, has been presented.
    #[func]
    pub fn has_visited(&self, dialogue: StringName, beat: i64) -> bool {
        let (Some(memory), Some(content), Some(point)) = (
            self.memory.as_ref(),
            current(&self.content),
            u32::try_from(beat).ok().and_then(StateId::of_beat),
        ) else {
            return false;
        };
        let text = dialogue.to_string();
        let talk = content.talks.iter().find(|talk| talk.name == text);
        talk.is_some_and(|talk| memory.visited(talk.id, point))
    }

    /// How many lines and choices are remembered of this conversation (at most 64).
    #[func]
    pub fn history_count(&self) -> i64 {
        self.session
            .as_ref()
            .map_or(0, |session| whole(session.history().count()))
    }

    /// A save taken half way through actions could repeat them when it is loaded.
    fn saving_refused(&self) -> bool {
        let lent = self.actions.is_lent();
        if lent {
            fail(&["RPG: the conversation is at work and cannot be saved."]);
        }
        lent
    }

    #[func]
    pub fn save_memory(&self) -> PackedByteArray {
        if self.saving_refused() {
            return PackedByteArray::new();
        }
        match self.memory.as_ref().map(Memory::to_bytes) {
            Some(Ok(bytes)) => PackedByteArray::from(bytes),
            Some(Err(error)) => {
                fail(&["RPG: the memory was not saved: ", why(error), "."]);
                PackedByteArray::new()
            }
            None => PackedByteArray::new(),
        }
    }

    /// Takes a saved memory back. What the dialogues no longer have is dropped, and a warning
    /// counts it.
    #[func]
    pub fn load_memory(&mut self, bytes: PackedByteArray) -> bool {
        let lent = self.actions.is_lent();
        let (Some(memory), Some(content)) = (self.memory.as_mut(), self.content.as_ref()) else {
            return false;
        };
        if lent {
            return false;
        }
        match memory.restore(content.scripts.as_ref(), bytes.as_slice()) {
            Ok(dropped) => {
                if dropped > 0 {
                    warn(&[
                        "RPG: saved numbers and marks of beats seen that the dialogues no ",
                        "longer have, or that could not be read, and were dropped: ",
                        &dropped.to_string(),
                        ".",
                    ]);
                }
                true
            }
            Err(error) => {
                warn(&["RPG: the saved memory was not loaded: ", why(error), "."]);
                false
            }
        }
    }

    /// The conversation under way, to resume it after loading.
    #[func]
    pub fn save_session(&self) -> PackedByteArray {
        if self.saving_refused() {
            return PackedByteArray::new();
        }
        let (Some(session), Some(content)) = (self.session.as_ref(), current(&self.content)) else {
            return PackedByteArray::new();
        };
        let bytes = session
            .to_bytes(content.scripts.as_ref(), content.memory_schema)
            .ok();
        bytes.map_or_else(PackedByteArray::new, PackedByteArray::from)
    }

    /// Resumes a saved conversation; refused if a dialogue changed since.
    #[func]
    pub fn load_session(&mut self, bytes: PackedByteArray) -> bool {
        let Some(content) = current(&self.content) else {
            return false;
        };
        // The session under way waits for its actions: it is not replaced meanwhile.
        if self.actions.is_lent() {
            return false;
        }
        match Session::from_bytes(
            content.scripts.as_ref(),
            content.memory_schema,
            bytes.as_slice(),
        ) {
            Ok(session) => {
                let shown = session.prompt();
                let over = session.is_over();
                self.session = Some(session);
                match shown {
                    Some(prompt) => self.show(Flow::Suspended(prompt)),
                    None if over => self.show(Flow::Ended),
                    None => {}
                }
                true
            }
            Err(_) => {
                fail(&["RPG: the saved conversation was refused."]);
                false
            }
        }
    }
}
