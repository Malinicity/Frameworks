// The content of the document, as written by the compiler. Do not edit.

use dialogue_core::run::Cx;
use dialogue_core::{Action, Choice, ChoiceSet, ChoiceState, DialogueError, DialogueId, Input, Library, Prompt, Script, Segment, SpeakerId, StateId, Step, Value, ValueError, VarId};

const _: () = assert!(64 == dialogue_core::run::MAX_ACTIONS);

pub const TURNS: DialogueId = DialogueId(0);
pub const TURNS_STATES: usize = 21;

static T0_0: [Segment; 1] = [Segment::Plain("Start.")];
static T0_2: [Segment; 1] = [Segment::Plain("After.")];
static T0_6_0: [Segment; 1] = [Segment::Plain("Show the map.")];
static T0_6_1: [Segment; 1] = [Segment::Plain("Pay.")];
static T0_6_1D: [Segment; 1] = [Segment::Plain("No coin.")];
static T0_6_2: [Segment; 1] = [Segment::Plain("Go in.")];
static M0_6: [Choice; 3] = [
    Choice {
        text: &T0_6_0,
        disabled_text: None,
    },
    Choice {
        text: &T0_6_1,
        disabled_text: Some(&T0_6_1D),
    },
    Choice {
        text: &T0_6_2,
        disabled_text: None,
    },
];
static T0_9: [Segment; 5] = [Segment::Plain("Back, "), Segment::Variable(VarId::Session(0)), Segment::Plain(". Visit "), Segment::Variable(VarId::Persistent(0)), Segment::Plain(".")];
struct Turns;

impl Script for Turns {
    fn hash(&self) -> u64 {
        0x68c9a051ad1247cc
    }

    fn advance(&self, cx: &mut Cx<'_>, input: Input) -> Step {
        let mut state = cx.session.state().0;
        loop {
            match state {
                0 => {
                    cx.session.goto(StateId(2));
                    cx.presenting(StateId(0));
                    return Step::Prompt(Prompt::Line {
                        speaker: SpeakerId(1),
                        portrait: 0,
                        text: &T0_0,
                        voice: None,
                    });
                }
                2 => {
                    if !cx.act(Action::AddTag(3)) {
                        return Step::Failed(DialogueError::ActionLimit);
                    }
                    state = 4;
                }
                4 => {
                    cx.session.goto(StateId(6));
                    cx.presenting(StateId(4));
                    return Step::Prompt(Prompt::Line {
                        speaker: SpeakerId(1),
                        portrait: 0,
                        text: &T0_2,
                        voice: None,
                    });
                }
                6 => {
                    cx.session.goto(StateId(7));
                    cx.presenting(StateId(6));
                    return Step::Prompt(Prompt::Input(VarId::Session(0)));
                }
                7 => match &input {
                    Input::Text(typed) => {
                        if let Err(error) = cx.session.set_text(0, typed) {
                            return Step::Failed(DialogueError::Value(error));
                        }
                        state = 8;
                    }
                    _ => return Step::Failed(DialogueError::UnexpectedInput),
                },
                8 => {
                    cx.session.goto(StateId(9));
                    cx.presenting(StateId(8));
                    return Step::Prompt(Prompt::Wait(1.5_f32));
                }
                9 => match &input {
                    Input::Continue => {
                        state = 10;
                    }
                    _ => return Step::Failed(DialogueError::UnexpectedInput),
                },
                10 => {
                    cx.session.goto(StateId(11));
                    cx.presenting(StateId(10));
                    return Step::Prompt(Prompt::WaitEvent(7));
                }
                11 => match &input {
                    Input::Continue => {
                        state = 12;
                    }
                    _ => return Step::Failed(DialogueError::UnexpectedInput),
                },
                12 => {
                    let Some(mut set) = ChoiceSet::new(&M0_6) else {
                        return Step::End;
                    };
                    set.set(0, shown(cx.view.item_count(0) >= 1, true));
                    set.set(1, shown(true, cx.view.item_count(1) >= 1));
                    cx.session.goto(StateId(13));
                    cx.presenting(StateId(12));
                    return Step::Prompt(Prompt::Choices(set));
                }
                13 => match &input {
                    Input::Choose(0) => state = 20,
                    Input::Choose(1) => state = 20,
                    Input::Choose(2) => state = 14,
                    _ => return Step::Failed(DialogueError::UnexpectedInput),
                },
                14 => {
                    if !cx.act(Action::PlayCue(1)) {
                        return Step::Failed(DialogueError::ActionLimit);
                    }
                    state = 16;
                }
                16 => {
                    cx.session.goto(StateId(18));
                    return Step::Call {
                        dialogue: DialogueId(1),
                        entry: StateId(0),
                    };
                }
                18 => {
                    cx.session.goto(StateId(20));
                    cx.presenting(StateId(18));
                    return Step::Prompt(Prompt::Line {
                        speaker: SpeakerId(1),
                        portrait: 0,
                        text: &T0_9,
                        voice: None,
                    });
                }
                20 => return Step::Return,
                _ => return Step::End,
            }
            if !cx.next_transition() {
                return Step::Failed(DialogueError::StepBudget);
            }
        }
    }

    fn restore_prompt(&self, at: StateId, resume: StateId, masks: (u16, u16)) -> Option<Prompt> {
        match (at.0, resume.0) {
            (0, 2) if masks == (0, 0) => Some(Prompt::Line {
                speaker: SpeakerId(1),
                portrait: 0,
                text: &T0_0,
                voice: None,
            }),
            (4, 6) if masks == (0, 0) => Some(Prompt::Line {
                speaker: SpeakerId(1),
                portrait: 0,
                text: &T0_2,
                voice: None,
            }),
            (6, 7) if masks == (0, 0) => Some(Prompt::Input(VarId::Session(0))),
            (8, 9) if masks == (0, 0) => Some(Prompt::Wait(1.5_f32)),
            (10, 11) if masks == (0, 0) => Some(Prompt::WaitEvent(7)),
            (12, 13) => ChoiceSet::restored(&M0_6, masks.0, masks.1).map(Prompt::Choices),
            (18, 20) if masks == (0, 0) => Some(Prompt::Line {
                speaker: SpeakerId(1),
                portrait: 0,
                text: &T0_9,
                voice: None,
            }),
            _ => None,
        }
    }
}

pub const INNER: DialogueId = DialogueId(1);
pub const INNER_STATES: usize = 9;

static T1_3: [Segment; 1] = [Segment::Plain("Inside.")];
struct Inner;

impl Script for Inner {
    fn hash(&self) -> u64 {
        0x1e489b491a0c7aa6
    }

    fn advance(&self, cx: &mut Cx<'_>, _input: Input) -> Step {
        let mut state = cx.session.state().0;
        loop {
            match state {
                0 => {
                    let seen = match cx.memory.declare(0, Value::Int(0)).and_then(|()| cx.memory.get(0)) {
                        Ok(Value::Int(seen)) => seen,
                        Ok(_) => {
                            return Step::Failed(DialogueError::Value(ValueError::Type));
                        }
                        Err(error) => return Step::Failed(DialogueError::Value(error)),
                    };
                    let Some(next) = seen.checked_add(1) else {
                        return Step::Failed(DialogueError::CounterOverflow);
                    };
                    if let Err(error) = cx.memory.set(0, Value::Int(next)) {
                        return Step::Failed(DialogueError::Value(error));
                    }
                    state = 2;
                }
                2 => {
                    if !cx.act(Action::SendEvent(2)) {
                        return Step::Failed(DialogueError::ActionLimit);
                    }
                    state = 4;
                }
                4 => {
                    cx.session.goto(StateId(6));
                    return Step::Call {
                        dialogue: DialogueId(2),
                        entry: StateId(0),
                    };
                }
                6 => {
                    cx.session.goto(StateId(8));
                    cx.presenting(StateId(6));
                    return Step::Prompt(Prompt::Line {
                        speaker: SpeakerId(2),
                        portrait: 0,
                        text: &T1_3,
                        voice: None,
                    });
                }
                8 => return Step::Return,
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
                speaker: SpeakerId(2),
                portrait: 0,
                text: &T1_3,
                voice: None,
            }),
            _ => None,
        }
    }
}

pub const DEEP: DialogueId = DialogueId(2);
pub const DEEP_STATES: usize = 3;

struct Deep;

impl Script for Deep {
    fn hash(&self) -> u64 {
        0xfb70439ee20a58f8
    }

    fn advance(&self, cx: &mut Cx<'_>, _input: Input) -> Step {
        let mut state = cx.session.state().0;
        loop {
            match state {
                0 => {
                    if !cx.act(Action::SendEvent(5)) {
                        return Step::Failed(DialogueError::ActionLimit);
                    }
                    state = 2;
                }
                2 => return Step::Return,
                _ => return Step::End,
            }
            if !cx.next_transition() {
                return Step::Failed(DialogueError::StepBudget);
            }
        }
    }

    fn restore_prompt(&self, _: StateId, _: StateId, _: (u16, u16)) -> Option<Prompt> {
        None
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
            TURNS => Some(&Turns as &dyn Script),
            INNER => Some(&Inner as &dyn Script),
            DEEP => Some(&Deep as &dyn Script),
            _ => None,
        }
    }
}
