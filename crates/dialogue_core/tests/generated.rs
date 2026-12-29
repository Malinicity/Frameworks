//! The dialogues the compiler writes, compiled and run. The text is kept in
//! `compiler/tests/golden`, where the compiler test holds it to what is written.

use dialogue_core::{
    Action, DialogueError, DialogueId, Flow, Input, Memory, Prompt, ReadView, Session, StateId,
    Value,
};
use snapshot::{SnapshotError, Writer};

#[allow(dead_code)]
mod turns {
    include!("../../compiler/tests/golden/turns.rs");
}

const MEANING: u64 = 0x7475_726e;

/// Holds nothing: the first answer is hidden and the second grayed.
struct Poor;

impl ReadView for Poor {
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
    let shape = [
        (turns::TURNS, turns::TURNS_STATES),
        (turns::INNER, turns::INNER_STATES),
        (turns::DEEP, turns::DEEP_STATES),
    ];
    Memory::new(1, &shape).with_schema(MEANING)
}

fn give(
    session: &mut Session,
    memory: &mut Memory,
    actions: &mut Vec<Action>,
    input: Input,
) -> Result<Flow, DialogueError> {
    session.advance(&turns::Dialogues, memory, &Poor, actions, input)
}

/// The session as a runner would take it back from its save.
fn reloaded(session: &Session) -> Option<Session> {
    let bytes = session.to_bytes(&turns::Dialogues, MEANING).ok()?;
    let back = Session::from_bytes(&turns::Dialogues, MEANING, &bytes).ok()?;
    let again = back.to_bytes(&turns::Dialogues, MEANING).ok()?;
    let same = again == bytes
        && back.prompt() == session.prompt()
        && back.state() == session.state()
        && back.history().eq(session.history());
    same.then_some(back)
}

/// A wrong input is refused and the session saves as it did before it.
fn refused(
    session: &mut Session,
    memory: &mut Memory,
    input: Input,
    error: DialogueError,
) -> Option<()> {
    let before = session.to_bytes(&turns::Dialogues, MEANING).ok()?;
    let mut actions = Vec::new();
    assert_eq!(
        give(session, memory, &mut actions, input),
        Err(error),
        "a wrong input"
    );
    assert!(actions.is_empty());
    assert_eq!(
        session.to_bytes(&turns::Dialogues, MEANING).ok(),
        Some(before)
    );
    Some(())
}

/// The inputs that answer each prompt of the conversation in turn.
fn answers() -> [Input; 7] {
    [
        Input::Continue,
        Input::Continue,
        Input::Text(String::from("Ana")),
        Input::Continue,
        Input::Event(7),
        Input::Choose(2),
        Input::Continue,
    ]
}

fn played() -> Option<()> {
    let mut memory = memory();
    let mut actions = Vec::new();
    let mut session = Session::new(turns::TURNS, StateId(0));
    give(&mut session, &mut memory, &mut actions, Input::Continue).ok()?;
    let mut prompts = Vec::new();
    for (turn, input) in answers().into_iter().enumerate() {
        // Saved and taken back at every prompt: nothing runs again for it.
        session = reloaded(&session)?;
        prompts.push(session.prompt()?);
        match turn {
            3 => refused(
                &mut session,
                &mut memory,
                Input::Choose(0),
                DialogueError::BadChoice,
            )?,
            4 => {
                let wrong = DialogueError::UnexpectedInput;
                let typed = Input::Text(String::from("x"));
                refused(&mut session, &mut memory, typed, wrong)?;
                refused(&mut session, &mut memory, Input::Event(8), wrong)?;
                refused(&mut session, &mut memory, Input::Continue, wrong)?;
            }
            5 => {
                let Some(Prompt::Choices(set)) = session.prompt() else {
                    return None;
                };
                assert_eq!(set.masks(), (0b100, 0b001));
                assert_eq!(set.visible().count(), 2);
                let wrong = DialogueError::UnexpectedInput;
                refused(&mut session, &mut memory, Input::Continue, wrong)?;
                let gray = DialogueError::BadChoice;
                refused(&mut session, &mut memory, Input::Choose(1), gray)?;
                refused(&mut session, &mut memory, Input::Choose(0), gray)?;
            }
            _ => {}
        }
        give(&mut session, &mut memory, &mut actions, input).ok()?;
    }
    assert!(matches!(
        prompts.as_slice(),
        [
            Prompt::Line { .. },
            Prompt::Line { .. },
            Prompt::Input(_),
            Prompt::Wait(_),
            Prompt::WaitEvent(7),
            Prompt::Choices(_),
            Prompt::Line { .. },
        ]
    ));
    // The calls two deep queued theirs in order, after those of the caller.
    assert_eq!(
        actions,
        [
            Action::AddTag(3),
            Action::PlayCue(1),
            Action::SendEvent(2),
            Action::SendEvent(5),
        ]
    );
    assert_eq!(memory.get(0), Ok(Value::Int(1)));
    assert_eq!(session.text(0), Some("Ana"));
    // The last line, inside `Inner`, was followed by the one after the call.
    assert_eq!((session.dialogue(), session.depth()), (turns::TURNS, 0));
    Some(())
}

#[test]
fn every_prompt_of_a_written_dialogue_is_saved_answered_and_delivered_once() {
    assert_eq!(played(), Some(()));
}

#[test]
fn a_counter_at_its_limit_inside_a_call_drops_the_whole_turn() {
    let mut memory = memory();
    assert!(memory.declare(0, Value::Int(i64::MAX)).is_ok());
    let mut actions = Vec::new();
    let mut session = Session::new(turns::TURNS, StateId(0));
    let mut last = give(&mut session, &mut memory, &mut actions, Input::Continue);
    // Up to the offer, whose last answer leads into the counter of `Inner`.
    for input in answers().into_iter().take(6) {
        assert!(last.is_ok(), "{last:?}");
        actions.clear();
        last = give(&mut session, &mut memory, &mut actions, input);
    }
    assert_eq!(last, Err(DialogueError::CounterOverflow));
    assert!(actions.is_empty(), "the cue of the same turn is dropped");
    assert_eq!(memory.get(0), Ok(Value::Int(i64::MAX)));
    assert!(session.is_over() && session.prompt().is_none());
    assert_eq!(session.dialogue(), turns::INNER);
}

/// The three dialogues are served by the numbers the text gives them.
#[test]
fn the_written_library_serves_its_dialogues() {
    use dialogue_core::Library;
    for id in [turns::TURNS, turns::INNER, turns::DEEP] {
        assert!(turns::Dialogues.script(id).is_some());
    }
    assert!(turns::Dialogues.script(DialogueId(3)).is_none());
}

/// A memory as version 2 wrote it: each mark at the point the beat led to.
fn older_memory(version: u16, marks: u64) -> Option<Vec<u8>> {
    let mut writer = Writer::new(u32::from_le_bytes(*b"DLM1"), version);
    writer.u64(MEANING);
    writer.u32(1);
    writer.u8(0);
    writer.u32(3);
    writer.u64(marks);
    writer.u64(0);
    writer.u64(0);
    writer.finish().ok()
}

fn bits(states: &[u32]) -> u64 {
    states.iter().fold(0, |held, state| held | (1 << state))
}

/// A line was kept where it led and a wait at its waiting point: both name one beat, so
/// they are read as that beat. What no single beat leads to is dropped and counted.
#[test]
fn an_older_memory_keeps_the_marks_that_name_one_beat() {
    // Lines lead to 2, 6 and 20; the waits are 7, 9, 11 and 13; nothing shown leads to 4.
    let old = older_memory(2, bits(&[2, 4, 6, 7, 9, 11, 13, 20]));
    let mut taken = memory();
    let dropped = old.and_then(|old| taken.restore(&turns::Dialogues, &old).ok());
    assert_eq!(dropped, Some(1));
    for state in 0..21 {
        let seen = [0, 4, 6, 8, 10, 12, 18].contains(&state);
        assert_eq!(taken.visited(turns::TURNS, StateId(state)), seen, "{state}");
    }
}

/// The first form says nothing of the content it was made for: it cannot be read.
#[test]
fn a_memory_that_does_not_name_its_content_is_refused() {
    let mut taken = memory();
    let old = older_memory(1, bits(&[2]));
    let refused = old.and_then(|old| taken.restore(&turns::Dialogues, &old).err());
    assert_eq!(refused, Some(SnapshotError::Version));
    assert!(!taken.visited(turns::TURNS, StateId(0)));
}
