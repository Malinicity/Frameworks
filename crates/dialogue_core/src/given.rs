//! Numbers a game gives a conversation before its first line: a price, an amount, how far the
//! game has gone. They take the slots from 0, so that the first branch and line can use them.

use crate::ids::{DialogueId, StateId, VarId};
use crate::prompt::Prompt;
use crate::run::{Library, Script};
use crate::session::{Memory, Session};
use crate::value::Value;

/// How many slots, from 0, a game may give a number.
pub const MAX_GIVEN: usize = 10;

/// Why the numbers of a game were refused.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum GivenError {
    /// More numbers than slots a game may give.
    TooMany,
    /// The library or the memory does not have this dialogue of the conversation.
    Unknown(DialogueId),
    /// The conversation keeps typed text in this slot.
    Typed(u8),
}

impl Session {
    /// A conversation that begins with `numbers` in the slots 0 onwards, all of them or none.
    /// The dialogue and those it calls share the slots: none of them may type into one given.
    pub fn with_numbers(
        library: &dyn Library,
        memory: &Memory,
        dialogue: DialogueId,
        entry: StateId,
        numbers: &[i64],
    ) -> Result<Self, GivenError> {
        if numbers.len() > MAX_GIVEN {
            return Err(GivenError::TooMany);
        }
        let mut session = Self::new(dialogue, entry);
        if numbers.is_empty() {
            return Ok(session);
        }
        let mut reached = vec![dialogue];
        let mut next = 0;
        while let Some(&at) = reached.get(next) {
            next += 1;
            let script = library.script(at).ok_or(GivenError::Unknown(at))?;
            let held = memory.shape.iter().find(|(id, _, _)| *id == at);
            let (_, _, states) = held.ok_or(GivenError::Unknown(at))?;
            if let Some(slot) = typed(script, *states, numbers.len()) {
                return Err(GivenError::Typed(slot));
            }
            for called in library.calls(at) {
                if !reached.contains(called) {
                    reached.push(*called);
                }
            }
        }
        for (slot, number) in session.locals.iter_mut().zip(numbers) {
            *slot = Some(Value::Int(*number));
        }
        Ok(session)
    }
}

/// The first slot under `given` that a dialogue asks the player to type into. Beat `i` shows its
/// prompt at state `2 * i` and waits for the answer at the one after.
fn typed(script: &dyn Script, states: usize, given: usize) -> Option<u8> {
    (0..states / 2).find_map(|beat| {
        let at = u32::try_from(beat).ok().and_then(StateId::of_beat)?;
        let waits = StateId(at.0.checked_add(1)?);
        match script.restore_prompt(at, waits, (0, 0)) {
            Some(Prompt::Input(VarId::Session(slot))) if usize::from(slot) < given => Some(slot),
            _ => None,
        }
    })
}
