//! The numbers of a conversation, compiled and run. The text is kept in
//! `compiler/tests/golden`, where the compiler test holds it to what is written.

use dialogue_core::{
    DialogueError, Flow, Input, Memory, Prompt, ReadView, Session, StateId, Value, VarId,
};

#[allow(dead_code)]
mod tally {
    include!("../../compiler/tests/golden/numbers.rs");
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

#[test]
fn a_number_is_set_added_to_and_decides_a_branch_and_an_answer() -> Result<(), DialogueError> {
    let mut session = Session::new(tally::TALLY, StateId(0));
    let mut memory = Memory::new(0, &[(tally::TALLY, tally::TALLY_STATES)]);
    let mut actions = Vec::new();
    let mut give = |session: &mut Session, input| {
        session.advance(
            &tally::Dialogues,
            &mut memory,
            &Nothing,
            &mut actions,
            input,
        )
    };
    // Set to three and two added: the branch that needs five leads to the line.
    let line = give(&mut session, Input::Continue)?;
    assert!(matches!(line, Flow::Suspended(Prompt::Line { .. })));
    let held = session.get(&Memory::new(0, &[]), VarId::Session(1));
    assert_eq!(held, Ok(Value::Int(5)));
    // The answer needs six: it is on offer and cannot be taken.
    let Flow::Suspended(Prompt::Choices(set)) = give(&mut session, Input::Continue)? else {
        return Err(DialogueError::UnexpectedInput);
    };
    assert_eq!(set.enabled_mask(), 0);
    assert_eq!(
        give(&mut session, Input::Choose(0)),
        Err(DialogueError::BadChoice)
    );
    assert!(actions.is_empty());
    Ok(())
}
