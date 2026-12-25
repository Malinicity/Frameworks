// The content of the document, as written by the compiler. Do not edit.

use dialogue_core::run::Cx;
use dialogue_core::{Choice, ChoiceSet, ChoiceState, DialogueError, DialogueId, Input, Library, Prompt, Script, Segment, SpeakerId, StateId, Step, Value, ValueError, VarId};

const _: () = assert!(64 == dialogue_core::run::MAX_ACTIONS);

pub const TALLY: DialogueId = DialogueId(0);
pub const TALLY_STATES: usize = 11;

static T0_3: [Segment; 3] = [Segment::Plain("You have "), Segment::Variable(VarId::Session(1)), Segment::Plain(".")];
static T0_4_0: [Segment; 1] = [Segment::Plain("Spend.")];
static T0_4_0D: [Segment; 1] = [Segment::Plain("Too few.")];
static M0_4: [Choice; 1] = [
    Choice {
        text: &T0_4_0,
        disabled_text: Some(&T0_4_0D),
    },
];
struct Tally;

impl Script for Tally {
    fn hash(&self) -> u64 {
        0x55a3b8693747373b
    }

    fn advance(&self, cx: &mut Cx<'_>, input: Input) -> Step {
        if let Err(error) = cx.session.declare(1, Value::Int(0)) {
            return Step::Failed(DialogueError::Value(error));
        }
        let mut state = cx.session.state().0;
        loop {
            match state {
                0 => {
                    if let Err(error) = cx.session.set(cx.memory, VarId::Session(1), Value::Int(3)) {
                        return Step::Failed(DialogueError::Value(error));
                    }
                    state = 2;
                }
                2 => {
                    let held = match cx.session.get(cx.memory, VarId::Session(1)) {
                        Ok(Value::Int(held)) => held,
                        Ok(_) => {
                            return Step::Failed(DialogueError::Value(ValueError::Type));
                        }
                        Err(error) => return Step::Failed(DialogueError::Value(error)),
                    };
                    let Some(next) = held.checked_add(2) else {
                        return Step::Failed(DialogueError::CounterOverflow);
                    };
                    if let Err(error) = cx.session.set(cx.memory, VarId::Session(1), Value::Int(next)) {
                        return Step::Failed(DialogueError::Value(error));
                    }
                    state = 4;
                }
                4 => {
                    state = if matches!(cx.session.get(cx.memory, VarId::Session(1)), Ok(Value::Int(held)) if held >= 5) { 6 } else { 10 };
                }
                6 => {
                    cx.session.goto(StateId(8));
                    cx.presenting(StateId(6));
                    return Step::Prompt(Prompt::Line {
                        speaker: SpeakerId(1),
                        portrait: 0,
                        text: &T0_3,
                        voice: None,
                    });
                }
                8 => {
                    let Some(mut set) = ChoiceSet::new(&M0_4) else {
                        return Step::End;
                    };
                    set.set(0, shown(true, matches!(cx.session.get(cx.memory, VarId::Session(1)), Ok(Value::Int(held)) if held >= 6)));
                    cx.session.goto(StateId(9));
                    cx.presenting(StateId(8));
                    return Step::Prompt(Prompt::Choices(set));
                }
                9 => match &input {
                    Input::Choose(0) => state = 10,
                    _ => return Step::Failed(DialogueError::UnexpectedInput),
                },
                10 => return Step::Return,
                _ => return Step::End,
            }
            if !cx.next_transition() {
                return Step::Failed(DialogueError::StepBudget);
            }
        }
    }

    fn restore_prompt(&self, at: StateId, resume: StateId, masks: (u16, u16)) -> Option<Prompt> {
        match (at.0, resume.0) {
            (6, 8) if masks == (0, 0) => Some(Prompt::Line {
                speaker: SpeakerId(1),
                portrait: 0,
                text: &T0_3,
                voice: None,
            }),
            (8, 9) => ChoiceSet::restored(&M0_4, masks.0, masks.1).map(Prompt::Choices),
            _ => None,
        }
    }
}

/// How an answer shows: hidden if it is not on offer, grayed if it cannot be taken.
fn shown(offered: bool, usable: bool) -> ChoiceState {
    match (offered, usable) {
        (false, _) => ChoiceState::Hidden,
        (true, false) => ChoiceState::Disabled,
        (true, true) => ChoiceState::Enabled,
    }
}

pub struct Dialogues;

impl Library for Dialogues {
    fn script(&self, id: DialogueId) -> Option<&dyn Script> {
        match id {
            TALLY => Some(&Tally as &dyn Script),
            _ => None,
        }
    }
}
