//! One conversation, and the memory a player carries between them.

use crate::ids::{ActorId, DialogueId, SpeakerId, StateId, VarId};
use crate::prompt::Prompt;
use crate::value::{Value, ValueError};
use snapshot::Moved;

/// Dialogues that may be waiting on one another.
pub const MAX_DEPTH: usize = 8;
/// Variables one session keeps.
pub const MAX_LOCALS: usize = 32;
/// Participants one conversation names.
pub const MAX_ACTORS: usize = 4;
/// Entries of the history.
pub const HISTORY: usize = 64;
/// Texts a player may type in one session, and their length in bytes.
pub const MAX_TEXTS: usize = 4;
pub const MAX_TEXT_BYTES: usize = 256;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Seen {
    Line(SpeakerId),
    Choice(u8),
}

/// What happened at a point of a dialogue.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Entry {
    pub dialogue: DialogueId,
    pub state: StateId,
    pub seen: Seen,
}

/// What a player remembers across conversations: saved variables and the
/// points they have been through.
#[derive(Clone, Debug)]
pub struct Memory {
    pub(crate) vars: Vec<Option<Value>>,
    /// Per dialogue: its number, where its bits start, and how many states it has.
    pub(crate) shape: Vec<(DialogueId, usize, usize)>,
    pub(crate) visited: Vec<u64>,
    /// What a turn overwrote, so that a turn that fails puts it back.
    undo: [Option<(u16, Value)>; UNDO],
    recording: bool,
    schema: u64,
    /// The dialogues as a saved memory calls them.
    pub(crate) named: Vec<Named>,
    pub(crate) moved: Moved,
    /// What the random ways of the conversations are drawn from.
    pub(crate) seed: u64,
    /// How many random ways each dialogue has taken, in the order of `shape`.
    pub(crate) picks: Vec<u32>,
    /// The counts before the turn, so that a turn that fails puts them back.
    picks_held: Vec<u32>,
}

/// The name of a dialogue and the identity of each point of it that can be marked.
#[derive(Clone, Debug)]
pub(crate) struct Named {
    pub(crate) dialogue: DialogueId,
    pub(crate) name: Box<str>,
    pub(crate) points: Vec<(StateId, u64)>,
}

/// Distinct saved variables one turn may change: the counters a game keeps are fewer.
const UNDO: usize = 10;

impl Memory {
    /// `dialogues` lists each dialogue with its number of states.
    #[must_use]
    pub fn new(vars: usize, dialogues: &[(DialogueId, usize)]) -> Self {
        let mut shape = Vec::with_capacity(dialogues.len());
        let mut words = 0;
        for (id, states) in dialogues {
            shape.push((*id, words, *states));
            words += states.div_ceil(64);
        }
        Self {
            vars: vec![None; vars],
            shape,
            visited: vec![0; words],
            undo: [None; UNDO],
            recording: false,
            schema: 0,
            named: Vec::new(),
            moved: Moved::default(),
            seed: 0,
            picks: vec![0; dialogues.len()],
            picks_held: vec![0; dialogues.len()],
        }
    }

    /// The signature of the content this memory belongs to; zero when it has none. Only a
    /// record of an earlier form, which names nothing, is checked against it.
    #[must_use]
    pub const fn schema(&self) -> u64 {
        self.schema
    }

    /// The same memory bound to the signature of its content.
    #[must_use]
    pub const fn with_schema(mut self, schema: u64) -> Self {
        self.schema = schema;
        self
    }

    /// Declares a saved variable with the type and start value of `value`.
    pub fn declare(&mut self, number: u16, value: Value) -> Result<(), ValueError> {
        value.accepts(value)?;
        if matches!(value, Value::Text(_)) {
            return Err(ValueError::Type);
        }
        let slot = self
            .vars
            .get_mut(usize::from(number))
            .ok_or(ValueError::Unknown)?;
        if slot.is_none() {
            *slot = Some(value);
        }
        Ok(())
    }

    pub fn get(&self, number: u16) -> Result<Value, ValueError> {
        self.vars
            .get(usize::from(number))
            .and_then(|slot| *slot)
            .ok_or(ValueError::Unknown)
    }

    pub fn set(&mut self, number: u16, value: Value) -> Result<(), ValueError> {
        let slot = self
            .vars
            .get_mut(usize::from(number))
            .ok_or(ValueError::Unknown)?;
        let held = slot.ok_or(ValueError::Unknown)?;
        held.accepts(value)?;
        if self.recording {
            let known = self.undo.iter().flatten().any(|(at, _)| *at == number);
            if !known {
                let free = self.undo.iter_mut().find(|entry| entry.is_none());
                *free.ok_or(ValueError::TooMany)? = Some((number, held));
            }
        }
        if let Some(slot) = self.vars.get_mut(usize::from(number)) {
            *slot = Some(value);
        }
        Ok(())
    }

    /// Starts keeping what a turn overwrites.
    pub(crate) fn begin(&mut self) {
        self.undo = [None; UNDO];
        self.recording = true;
        // Two lists of one length: nothing is allocated.
        self.picks_held.clone_from(&self.picks);
    }

    /// Ends the turn; with `undo` what it changed goes back to what it was.
    pub(crate) fn end(&mut self, undo: bool) {
        self.recording = false;
        if undo {
            for (number, value) in self.undo.iter().flatten() {
                if let Some(slot) = self.vars.get_mut(usize::from(*number)) {
                    *slot = Some(*value);
                }
            }
            self.picks.clone_from(&self.picks_held);
        }
        self.undo = [None; UNDO];
    }

    pub(crate) fn bit(&self, dialogue: DialogueId, state: StateId) -> Option<(usize, u64)> {
        let (_, start, states) = self.shape.iter().find(|(id, _, _)| *id == dialogue)?;
        let at = usize::try_from(state.0).ok().filter(|at| at < states)?;
        Some((start + at / 64, 1 << (at % 64)))
    }

    pub(crate) fn visit(&mut self, dialogue: DialogueId, state: StateId) {
        if let Some((word, bit)) = self.bit(dialogue, state)
            && let Some(held) = self.visited.get_mut(word)
        {
            *held |= bit;
        }
    }

    /// Whether this point has presented a prompt to the player.
    #[must_use]
    pub fn visited(&self, dialogue: DialogueId, state: StateId) -> bool {
        self.bit(dialogue, state)
            .and_then(|(word, bit)| self.visited.get(word).map(|held| held & bit != 0))
            .is_some_and(|seen| seen)
    }
}

/// A conversation under way.
#[derive(Clone, Debug)]
pub struct Session {
    pub(crate) dialogue: DialogueId,
    pub(crate) state: StateId,
    pub(crate) stack: [Option<(DialogueId, StateId)>; MAX_DEPTH],
    pub(crate) depth: u8,
    pub(crate) locals: [Option<Value>; MAX_LOCALS],
    pub(crate) texts: Vec<String>,
    pub(crate) actors: [Option<ActorId>; MAX_ACTORS],
    pub(crate) history: [Option<Entry>; HISTORY],
    pub(crate) head: usize,
    pub(crate) recorded: usize,
    /// The prompt on screen and the beat that produced it: the one place that knows what can be answered.
    pub(crate) pending: Option<(StateId, Prompt)>,
    /// A line that waits for the trade before it to settle, as the place it is shown from.
    pub(crate) unsettled: Option<(DialogueId, StateId, Option<SpeakerId>)>,
    pub(crate) ended: bool,
}

impl Session {
    #[must_use]
    pub fn new(dialogue: DialogueId, entry: StateId) -> Self {
        Self {
            dialogue,
            state: entry,
            stack: [None; MAX_DEPTH],
            depth: 0,
            locals: [None; MAX_LOCALS],
            texts: Vec::with_capacity(MAX_TEXTS),
            actors: [None; MAX_ACTORS],
            history: [None; HISTORY],
            head: 0,
            recorded: 0,
            pending: None,
            unsettled: None,
            ended: false,
        }
    }

    #[must_use]
    pub fn dialogue(&self) -> DialogueId {
        self.dialogue
    }

    /// The dialogue the conversation began with, whatever it has called since.
    #[must_use]
    pub fn root(&self) -> DialogueId {
        let first = self.stack.first().copied().flatten();
        first.map_or(self.dialogue, |(dialogue, _)| dialogue)
    }

    #[must_use]
    pub fn state(&self) -> StateId {
        self.state
    }

    /// What the player is being asked now; none before the first input and after the end.
    #[must_use]
    pub fn prompt(&self) -> Option<Prompt> {
        self.pending.map(|(_, prompt)| prompt)
    }

    #[must_use]
    pub fn is_over(&self) -> bool {
        self.ended
    }

    /// Records what a trade held back once it has been made: the place is visited and its line
    /// is part of the history. Nothing happens when no trade was waiting.
    pub fn settle(&mut self, memory: &mut Memory) {
        let Some((dialogue, state, speaker)) = self.unsettled.take() else {
            return;
        };
        memory.visit(dialogue, state);
        if let Some(speaker) = speaker {
            self.remember(Seen::Line(speaker));
        }
    }

    /// Closes the conversation because a trade was refused: what it held back is never recorded.
    pub fn refuse(&mut self) {
        self.unsettled = None;
        self.pending = None;
        self.ended = true;
    }

    /// Where the dialogue resumes after the next input: written by generated code.
    pub fn goto(&mut self, state: StateId) {
        self.state = state;
    }

    /// Names who takes part in a role.
    pub fn set_actor(&mut self, role: usize, actor: ActorId) -> bool {
        match self.actors.get_mut(role) {
            Some(slot) => {
                *slot = Some(actor);
                true
            }
            None => false,
        }
    }

    #[must_use]
    pub fn actor(&self, role: usize) -> Option<ActorId> {
        self.actors.get(role).copied().flatten()
    }

    /// Declares a session variable with the type and start value of `value`.
    pub fn declare(&mut self, number: u8, value: Value) -> Result<(), ValueError> {
        value.accepts(value)?;
        let slot = self
            .locals
            .get_mut(usize::from(number))
            .ok_or(ValueError::Unknown)?;
        if slot.is_none() {
            *slot = Some(value);
        }
        Ok(())
    }

    /// Reads a variable of either scope.
    pub fn get(&self, memory: &Memory, var: VarId) -> Result<Value, ValueError> {
        match var {
            VarId::Session(number) => self
                .locals
                .get(usize::from(number))
                .copied()
                .flatten()
                .ok_or(ValueError::Unknown),
            VarId::Persistent(number) => memory.get(number),
        }
    }

    /// Writes a variable of either scope; the type may not change.
    pub fn set(&mut self, memory: &mut Memory, var: VarId, value: Value) -> Result<(), ValueError> {
        match var {
            VarId::Session(number) => {
                let slot = self
                    .locals
                    .get_mut(usize::from(number))
                    .ok_or(ValueError::Unknown)?;
                let held = slot.ok_or(ValueError::Unknown)?;
                held.accepts(value)?;
                *slot = Some(value);
                Ok(())
            }
            VarId::Persistent(number) => memory.set(number, value),
        }
    }

    /// Keeps a text the player typed in a session variable.
    pub fn set_text(&mut self, number: u8, text: &str) -> Result<(), ValueError> {
        if text.len() > MAX_TEXT_BYTES {
            return Err(ValueError::Type);
        }
        // The variable is checked before a place is taken: a refusal keeps every place.
        let held = *self
            .locals
            .get(usize::from(number))
            .ok_or(ValueError::Unknown)?;
        let place = match held {
            Some(Value::Text(place)) => usize::from(place),
            Some(_) => return Err(ValueError::Type),
            None if self.texts.len() < MAX_TEXTS => {
                self.texts.push(String::new());
                self.texts.len() - 1
            }
            None => return Err(ValueError::Unknown),
        };
        let slot = self.texts.get_mut(place).ok_or(ValueError::Unknown)?;
        slot.clear();
        slot.push_str(text);
        let held = self
            .locals
            .get_mut(usize::from(number))
            .ok_or(ValueError::Unknown)?;
        *held = Some(Value::Text(
            u8::try_from(place).map_err(|_| ValueError::Unknown)?,
        ));
        Ok(())
    }

    #[must_use]
    pub fn text(&self, number: u8) -> Option<&str> {
        let Some(Value::Text(place)) = self.locals.get(usize::from(number)).copied().flatten()
        else {
            return None;
        };
        self.texts.get(usize::from(place)).map(String::as_str)
    }

    pub(crate) fn remember(&mut self, seen: Seen) {
        let entry = Entry {
            dialogue: self.dialogue,
            state: self.state,
            seen,
        };
        if let Some(slot) = self.history.get_mut(self.head) {
            *slot = Some(entry);
        }
        self.head = (self.head + 1) % HISTORY;
        self.recorded = (self.recorded + 1).min(HISTORY);
    }

    /// What was said and chosen, oldest first; at most the last `HISTORY` entries.
    pub fn history(&self) -> impl Iterator<Item = &Entry> {
        let start = (self.head + HISTORY - self.recorded) % HISTORY;
        (0..self.recorded)
            .filter_map(move |step| self.history.get((start + step) % HISTORY)?.as_ref())
    }

    /// How many dialogues wait for this one to return.
    #[must_use]
    pub fn depth(&self) -> usize {
        usize::from(self.depth)
    }
}
