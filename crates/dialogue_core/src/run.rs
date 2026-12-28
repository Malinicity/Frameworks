//! Running a dialogue: the contract generated code fulfils, and the loop that
//! drives it between two suspension points.

use crate::ids::{DialogueId, StateId};
use crate::prompt::{Input, Prompt};
use crate::session::{MAX_TEXT_BYTES, Memory, Seen, Session};
use crate::value::ValueError;

/// What the game reads of the world while a dialogue runs. Reads only.
pub trait ReadView {
    fn has_tag(&self, key: u32) -> bool;
    fn item_count(&self, key: u32) -> i64;
    fn attribute(&self, key: u32) -> f64;
    /// The state number of a quest (see `quest_core::QuestState`).
    fn quest_state(&self, key: u32) -> u8;
    /// Whether a quest is under way with every required objective done: it can be turned in.
    fn quest_ready(&self, key: u32) -> bool;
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
    /// Takes `count` of item `key` and gives `units` of item `give`, whole or not at all. It is
    /// the only action of its run: nothing is queued before it or after it.
    Trade {
        key: u32,
        count: u32,
        give: u32,
        units: u32,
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
    remaining: &'a mut usize,
    presented_at: StateId,
}

/// Actions kept until the game takes them.
pub const MAX_ACTIONS: usize = 64;

impl Cx<'_> {
    /// Queues an action; false when the queue is full, which the dialogue must treat as a failure.
    pub fn act(&mut self, action: Action) -> bool {
        let trade = |held: &Action| matches!(held, Action::Trade { .. });
        // A trade is alone in its run: it is refused after another action, and nothing follows it.
        if self.actions.len() >= MAX_ACTIONS
            || (trade(&action) && !self.actions.is_empty())
            || self.actions.iter().any(trade)
        {
            return false;
        }
        self.actions.push(action);
        true
    }

    /// Counts one move between two states; false when the turn has spent its budget.
    pub fn next_transition(&mut self) -> bool {
        let Some(left) = self.remaining.checked_sub(1) else {
            return false;
        };
        *self.remaining = left;
        true
    }

    /// Names the state that produces the prompt about to be returned: the one memory records as
    /// seen, and the one a save rebuilds the prompt from.
    pub fn presenting(&mut self, at: StateId) {
        self.presented_at = at;
    }

    /// The way the random point `at` takes, among ways of these `weights`, counted in the
    /// player's memory (see `Memory::set_seed`).
    pub fn pick(&mut self, at: StateId, weights: &[u32]) -> Result<usize, DialogueError> {
        let dialogue = self.session.dialogue();
        self.memory
            .pick(dialogue, at, weights)
            .ok_or(DialogueError::BadChoice)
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
    /// The turn broke a limit or a rule: nothing it did is kept.
    Failed(DialogueError),
}

/// One generated dialogue: a match over its suspension points.
pub trait Script {
    /// Identifies the content, so that a save of an older version is refused.
    fn hash(&self) -> u64;
    /// Runs from the state in `cx.session` until the next point that needs the player.
    fn advance(&self, cx: &mut Cx<'_>, input: Input) -> Step;
    /// The prompt that state `at` showed when the dialogue was left to resume at `resume`, with the
    /// masks of its options. Runs no action. `None` when the three do not match any prompt.
    fn restore_prompt(&self, at: StateId, resume: StateId, masks: (u16, u16)) -> Option<Prompt>;
}

/// The generated dispatcher over dialogue ids.
pub trait Library {
    fn script(&self, id: DialogueId) -> Option<&dyn Script>;

    /// The identity of each point of a dialogue that can present a prompt: what memory keeps a
    /// mark under, so it must not depend on where the point stands among the others.
    fn points(&self, _: DialogueId) -> &[(StateId, u64)] {
        &[]
    }

    /// The dialogues a dialogue calls: they share the numbers and typed text of its
    /// conversation.
    fn calls(&self, _: DialogueId) -> &[DialogueId] {
        &[]
    }

    /// Dialogues renamed or removed since memories were saved: old name and new name, where an
    /// empty new name removes it.
    fn moved(&self) -> &[(&str, &str)] {
        &[]
    }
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
    /// The turn queued more actions than the game takes at once.
    ActionLimit,
    /// A local quest event of the document has no key.
    UnmappedEvent,
    /// A counter cannot go higher.
    CounterOverflow,
    /// The input does not answer the prompt on screen.
    UnexpectedInput,
    Value(ValueError),
}

/// Steps between two prompts before the run is stopped.
pub const STEP_BUDGET: usize = 256;

impl Session {
    /// Gives the session an input and runs it to its next prompt.
    ///
    /// An input that does not answer the prompt is refused before anything changes. A turn that
    /// breaks a limit once it has started closes the session and keeps nothing of what it did:
    /// no action is handed out and no saved variable is changed.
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
            self.pending = None;
            self.unsettled = None;
            return Ok(Flow::Ended);
        }
        let input = self.answer(input)?;
        if let Input::Choose(index) = &input {
            self.remember(Seen::Choice(*index));
        }
        self.pending = None;
        self.unsettled = None;
        let mark = actions.len();
        memory.begin();
        let result = self.run(library, memory, view, actions, input);
        memory.end(result.is_err());
        if result.is_err() {
            actions.truncate(mark);
            self.ended = true;
            self.pending = None;
            self.unsettled = None;
        }
        result
    }

    /// The input as the generated code takes it, if it answers what is on screen.
    fn answer(&self, input: Input) -> Result<Input, DialogueError> {
        match (self.prompt(), input) {
            (None | Some(Prompt::Line { .. } | Prompt::Wait(_)), Input::Continue) => {
                Ok(Input::Continue)
            }
            (Some(Prompt::WaitEvent(expected)), Input::Event(got)) if expected == got => {
                Ok(Input::Continue)
            }
            (Some(Prompt::Input(_)), Input::Text(text)) if text.len() <= MAX_TEXT_BYTES => {
                Ok(Input::Text(text))
            }
            (Some(Prompt::Choices(set)), Input::Choose(index))
                if u32::from(index) < u16::BITS && set.enabled_mask() >> index & 1 == 1 =>
            {
                Ok(Input::Choose(index))
            }
            (_, Input::Choose(_)) => Err(DialogueError::BadChoice),
            _ => Err(DialogueError::UnexpectedInput),
        }
    }

    fn run(
        &mut self,
        library: &dyn Library,
        memory: &mut Memory,
        view: &dyn ReadView,
        actions: &mut Vec<Action>,
        input: Input,
    ) -> Result<Flow, DialogueError> {
        let mut remaining = STEP_BUDGET;
        let mut input = input;
        loop {
            remaining = remaining.checked_sub(1).ok_or(DialogueError::StepBudget)?;
            let script = library
                .script(self.dialogue)
                .ok_or(DialogueError::UnknownDialogue(self.dialogue))?;
            let entered = self.state;
            let (step, presented_at) = {
                let mut cx = Cx {
                    session: self,
                    memory,
                    view,
                    actions,
                    remaining: &mut remaining,
                    presented_at: entered,
                };
                let step = script.advance(&mut cx, input);
                (step, cx.presented_at)
            };
            input = Input::Continue;
            match step {
                Step::Prompt(prompt) => {
                    let speaker = match prompt {
                        Prompt::Line { speaker, .. } => Some(speaker),
                        _ => None,
                    };
                    if actions
                        .iter()
                        .any(|held| matches!(held, Action::Trade { .. }))
                    {
                        // The line shows what the trade did: it counts once the trade is made.
                        self.unsettled = Some((self.dialogue, presented_at, speaker));
                    } else {
                        memory.visit(self.dialogue, presented_at);
                        if let Some(speaker) = speaker {
                            self.remember(Seen::Line(speaker));
                        }
                    }
                    self.pending = Some((presented_at, prompt));
                    return Ok(Flow::Suspended(prompt));
                }
                Step::End => {
                    self.ended = true;
                    return Ok(Flow::Ended);
                }
                Step::Failed(error) => return Err(error),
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
    }
}
