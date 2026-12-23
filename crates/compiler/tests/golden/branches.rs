// The content of the document, as written by the compiler. Do not edit.

use dialogue_core::run::Cx;
use dialogue_core::{Action, Choice, ChoiceSet, ChoiceState, DialogueError, DialogueId, Input, Library, Prompt, Script, Segment, SpeakerId, StateId, Step};

const _: () = assert!(64 == dialogue_core::run::MAX_ACTIONS);

pub const GIFT: DialogueId = DialogueId(0);
pub const GIFT_STATES: usize = 15;

static T0_1: [Segment; 1] = [Segment::Plain("Take this.")];
static T0_4: [Segment; 1] = [Segment::Plain("You have it already.")];
static T0_6_0: [Segment; 1] = [Segment::Plain("The secret.")];
static T0_6_1: [Segment; 1] = [Segment::Plain("Goodbye.")];
static M0_6: [Choice; 2] = [
    Choice {
        text: &T0_6_0,
        disabled_text: None,
    },
    Choice {
        text: &T0_6_1,
        disabled_text: None,
    },
];
struct Gift;

impl Script for Gift {
    fn hash(&self) -> u64 {
        0xb54af59665fa33cc
    }

    fn advance(&self, cx: &mut Cx<'_>, input: Input) -> Step {
        let mut state = cx.session.state().0;
        loop {
            match state {
                0 => {
                    state = if cx.view.has_tag(0) { 8 } else { 2 };
                }
                2 => {
                    cx.session.goto(StateId(4));
                    cx.presenting(StateId(2));
                    return Step::Prompt(Prompt::Line {
                        speaker: SpeakerId(1),
                        portrait: 0,
                        text: &T0_1,
                        voice: None,
                    });
                }
                4 => {
                    if !cx.act(Action::AddTag(0)) {
                        return Step::Failed(DialogueError::ActionLimit);
                    }
                    state = 6;
                }
                6 => {
                    if !cx.act(Action::GiveItem { key: 1, count: 1 }) {
                        return Step::Failed(DialogueError::ActionLimit);
                    }
                    state = 14;
                }
                8 => {
                    cx.session.goto(StateId(10));
                    cx.presenting(StateId(8));
                    return Step::Prompt(Prompt::Line {
                        speaker: SpeakerId(1),
                        portrait: 0,
                        text: &T0_4,
                        voice: None,
                    });
                }
                10 => {
                    state = if cx.view.item_count(1) >= 1 { 12 } else { 14 };
                }
                12 => {
                    let Some(mut set) = ChoiceSet::new(&M0_6) else {
                        return Step::End;
                    };
                    set.set(0, shown(cx.view.has_tag(2), true));
                    cx.session.goto(StateId(13));
                    cx.presenting(StateId(12));
                    return Step::Prompt(Prompt::Choices(set));
                }
                13 => match &input {
                    Input::Choose(0) => state = 14,
                    Input::Choose(1) => state = 14,
                    _ => return Step::Failed(DialogueError::UnexpectedInput),
                },
                14 => return Step::Return,
                _ => return Step::End,
            }
            if !cx.next_transition() {
                return Step::Failed(DialogueError::StepBudget);
            }
        }
    }

    fn restore_prompt(&self, at: StateId, resume: StateId, masks: (u16, u16)) -> Option<Prompt> {
        match (at.0, resume.0) {
            (2, 4) if masks == (0, 0) => Some(Prompt::Line {
                speaker: SpeakerId(1),
                portrait: 0,
                text: &T0_1,
                voice: None,
            }),
            (8, 10) if masks == (0, 0) => Some(Prompt::Line {
                speaker: SpeakerId(1),
                portrait: 0,
                text: &T0_4,
                voice: None,
            }),
            (12, 13) => ChoiceSet::restored(&M0_6, masks.0, masks.1).map(Prompt::Choices),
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
            GIFT => Some(&Gift as &dyn Script),
            _ => None,
        }
    }
}
