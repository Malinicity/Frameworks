//! Numbers a game gives a conversation before its first line. The scripts are written the way
//! the compiler writes them: beat `i` runs at state `2 * i` and waits at the one after.

use dialogue_core::run::Cx;
use dialogue_core::{
    DialogueId, Flow, GivenError, Input, Library, MAX_GIVEN, Memory, Prompt, ReadView, Script,
    Segment, Session, SpeakerId, StateId, Step, Value, VarId,
};

const ROOT: DialogueId = DialogueId(0);
const INNER: DialogueId = DialogueId(1);
static LINE: [Segment; 1] = [Segment::Variable(VarId::Session(0))];

fn line() -> Prompt {
    Prompt::Line {
        speaker: SpeakerId(1),
        portrait: 0,
        text: &LINE,
        voice: None,
    }
}

/// Says a line when slot 1 holds at least five, then calls the dialogue that asks.
struct Root;

impl Script for Root {
    fn hash(&self) -> u64 {
        1
    }

    fn advance(&self, cx: &mut Cx<'_>, _: Input) -> Step {
        if cx.session.state().0 == 0 {
            // What a turn declares: a number never set holds zero.
            if cx.session.declare(1, Value::Int(0)).is_err() {
                return Step::End;
            }
            if !matches!(
                cx.session.get(cx.memory, VarId::Session(1)),
                Ok(Value::Int(held)) if held >= 5
            ) {
                return Step::End;
            }
            cx.session.goto(StateId(2));
            cx.presenting(StateId(0));
            return Step::Prompt(line());
        }
        cx.session.goto(StateId(4));
        Step::Call {
            dialogue: INNER,
            entry: StateId(0),
        }
    }

    fn restore_prompt(&self, at: StateId, resume: StateId, masks: (u16, u16)) -> Option<Prompt> {
        match (at.0, resume.0) {
            (0, 2) if masks == (0, 0) => Some(line()),
            _ => None,
        }
    }
}

/// Asks the player into slot 2.
struct Inner;

impl Script for Inner {
    fn hash(&self) -> u64 {
        2
    }

    fn advance(&self, _: &mut Cx<'_>, _: Input) -> Step {
        Step::Return
    }

    fn restore_prompt(&self, at: StateId, resume: StateId, masks: (u16, u16)) -> Option<Prompt> {
        match (at.0, resume.0) {
            (0, 1) if masks == (0, 0) => Some(Prompt::Input(VarId::Session(2))),
            _ => None,
        }
    }
}

struct Scripts;

impl Library for Scripts {
    fn script(&self, id: DialogueId) -> Option<&dyn Script> {
        match id {
            ROOT => Some(&Root),
            INNER => Some(&Inner),
            _ => None,
        }
    }

    fn calls(&self, id: DialogueId) -> &[DialogueId] {
        match id {
            ROOT => &[INNER],
            _ => &[],
        }
    }
}

struct Nothing;

impl ReadView for Nothing {
    fn has_tag(&self, _: u32) -> bool {
        false
    }
    fn item_count(&self, _: u32) -> i64 {
        0
    }
    fn attribute(&self, _: u32) -> f64 {
        0.0
    }
    fn quest_ready(&self, _: u32) -> bool {
        false
    }
    fn quest_state(&self, _: u32) -> u8 {
        0
    }
}

fn memory() -> Memory {
    Memory::new(0, &[(ROOT, 5), (INNER, 3)])
}

fn begin(dialogue: DialogueId, numbers: &[i64]) -> Result<Session, GivenError> {
    Session::with_numbers(&Scripts, &memory(), dialogue, StateId(0), numbers)
}

#[test]
fn the_first_branch_and_line_see_the_given_numbers() -> Result<(), GivenError> {
    let mut session = begin(ROOT, &[41, 7])?;
    let mut memory = memory();
    let flow = session.advance(
        &Scripts,
        &mut memory,
        &Nothing,
        &mut Vec::new(),
        Input::Continue,
    );
    assert_eq!(flow, Ok(Flow::Suspended(line())));
    // Declaring the slot did not put zero over what the game gave.
    let held = session.get(&memory, VarId::Session(1));
    assert_eq!(held, Ok(Value::Int(7)));
    assert_eq!(session.get(&memory, VarId::Session(0)), Ok(Value::Int(41)));
    Ok(())
}

#[test]
fn more_numbers_than_slots_are_refused() {
    assert!(begin(INNER, &[0; 2]).is_ok());
    assert!(begin(ROOT, &[]).is_ok());
    let long = [0; MAX_GIVEN + 1];
    assert_eq!(begin(ROOT, &long).err(), Some(GivenError::TooMany));
}

#[test]
fn a_slot_of_typed_text_is_refused_in_the_dialogue_and_in_one_it_calls() {
    for dialogue in [ROOT, INNER] {
        assert!(begin(dialogue, &[1, 2]).is_ok());
        assert_eq!(
            begin(dialogue, &[1, 2, 3]).err(),
            Some(GivenError::Typed(2))
        );
    }
}

#[test]
fn a_dialogue_that_cannot_be_checked_is_refused() {
    let lost = DialogueId(9);
    assert_eq!(begin(lost, &[1]).err(), Some(GivenError::Unknown(lost)));
}
