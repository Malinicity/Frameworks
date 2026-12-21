//! Running a dialogue: the contract generated code fulfils, and the loop that
//! drives it between two suspension points.

use crate::ids::{DialogueId, StateId};
use crate::prompt::{Input, Prompt};
use crate::session::{Memory, Seen, Session};
use crate::value::ValueError;

/// What the game reads of the world while a dialogue runs. Reads only.
pub trait ReadView {
    fn has_tag(&self, key: u32) -> bool;
    fn item_count(&self, key: u32) -> i64;
    fn attribute(&self, key: u32) -> f64;
    /// The state number of a quest (see `quest_core::QuestState`).
    fn quest_state(&self, key: u32) -> u8;
}

/// A change a dialogue asks of another system. The game runs it through that
/// system's own gates; the dialogue never writes around them.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
    SendEvent(u32),
    AddTag(u32),
    RemoveTag(u32),
    GiveItem {
        key: u32,
        count: u32,
    },
    TakeItem {
        key: u32,
        count: u32,
    },
    StartQuest(u32),
    /// Tells the quests an event of this key happened.
    QuestEvent(u32),
    PlayCue(u32),
    /// Asks an ability to activate; it may refuse.
    ActivateAbility(u32),
}

/// What generated code works with at each step.
pub struct Cx<'a> {
    pub session: &'a mut Session,
    pub memory: &'a mut Memory,
    pub view: &'a dyn ReadView,
    actions: &'a mut Vec<Action>,
}

/// Actions kept until the game takes them.
pub const MAX_ACTIONS: usize = 64;

impl Cx<'_> {
    /// Queues an action; false when the queue is full, which the dialogue must treat as a failure.
    pub fn act(&mut self, action: Action) -> bool {
        if self.actions.len() >= MAX_ACTIONS {
            return false;
        }
        self.actions.push(action);
        true
    }
}

/// What a script does at one step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// Stops here and asks presentation.
    Prompt(Prompt),
    End,
    /// Runs another dialogue from `entry`, then comes back to the state set with `goto`.
    Call {
        dialogue: DialogueId,
        entry: StateId,
    },
    /// Ends this dialogue and goes back to its caller.
    Return,
}

/// One generated dialogue: a match over its suspension points.
pub trait Script {
    /// Identifies the content, so that a save of an older version is refused.
    fn hash(&self) -> u64;
    /// Runs from the state in `cx.session` until the next point that needs the player.
    fn advance(&self, cx: &mut Cx<'_>, input: Input) -> Step;
}

/// The generated dispatcher over dialogue ids.
pub trait Library {
    fn script(&self, id: DialogueId) -> Option<&dyn Script>;
}

/// Where a session stands after an input.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Flow {
    Suspended(Prompt),
    Ended,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DialogueError {
    UnknownDialogue(DialogueId),
    /// More steps than a frame may take: the dialogue loops without asking.
    StepBudget,
    /// Calls nested deeper than the stack holds.
    StackFull,
    /// The option is not on offer or cannot be taken.
    BadChoice,
    /// The session is over.
    Over,
    Value(ValueError),
}

/// Steps between two prompts before the run is stopped.
pub const STEP_BUDGET: usize = 256;

impl Session {
    /// Gives the session an input and runs it to its next prompt.
    pub fn advance(
        &mut self,
        library: &dyn Library,
        memory: &mut Memory,
        view: &dyn ReadView,
        actions: &mut Vec<Action>,
        input: Input,
    ) -> Result<Flow, DialogueError> {
        if self.ended {
            return Err(DialogueError::Over);
        }
        if input == Input::Cancel {
            self.ended = true;
            return Ok(Flow::Ended);
        }
        if let (Some(mask), Input::Choose(index)) = (self.offered, &input) {
            if u32::from(*index) >= u16::BITS || mask >> index & 1 == 0 {
                return Err(DialogueError::BadChoice);
            }
            self.remember(Seen::Choice(*index));
        } else if matches!(input, Input::Choose(_)) {
            return Err(DialogueError::BadChoice);
        }
        self.offered = None;
        let mut input = input;
        for _ in 0..STEP_BUDGET {
            let script = library
                .script(self.dialogue)
                .ok_or(DialogueError::UnknownDialogue(self.dialogue))?;
            let step = {
                let mut cx = Cx {
                    session: self,
                    memory,
                    view,
                    actions,
                };
                script.advance(&mut cx, input)
            };
            input = Input::Continue;
            match step {
                Step::Prompt(prompt) => {
                    memory.visit(self.dialogue, self.state);
                    match prompt {
                        Prompt::Line { speaker, .. } => self.remember(Seen::Line(speaker)),
                        Prompt::Choices(set) => self.offered = Some(set.enabled_mask()),
                        _ => {}
                    }
                    return Ok(Flow::Suspended(prompt));
                }
                Step::End => {
                    self.ended = true;
                    return Ok(Flow::Ended);
                }
                Step::Call { dialogue, entry } => {
                    let slot = self
                        .stack
                        .get_mut(usize::from(self.depth))
                        .ok_or(DialogueError::StackFull)?;
                    *slot = Some((self.dialogue, self.state));
                    self.depth += 1;
                    self.dialogue = dialogue;
                    self.state = entry;
                }
                Step::Return => {
                    let Some(depth) = self.depth.checked_sub(1) else {
                        self.ended = true;
                        return Ok(Flow::Ended);
                    };
                    let (dialogue, state) = self
                        .stack
                        .get_mut(usize::from(depth))
                        .and_then(Option::take)
                        .ok_or(DialogueError::StackFull)?;
                    self.depth = depth;
                    self.dialogue = dialogue;
                    self.state = state;
                }
            }
        }
        Err(DialogueError::StepBudget)
    }
}
