//! Memory keeps what was seen by the name of its dialogue and the identity of the point, so it
//! is taken by dialogues that changed since it was saved.

use dialogue_core::session::Memory;
use dialogue_core::{
    DialogueId, Input, Library, Prompt, ReadView, Script, Session, SpeakerId, StateId, Step, Value,
    run::Cx,
};
use snapshot::{SnapshotError, Writer};

/// A test whose steps may find nothing fails when one does.
fn check(body: impl FnOnce() -> Option<()>) {
    assert_eq!(body(), Some(()));
}

/// Every state presents a line, so a session marks the state it starts at.
struct Lines;

impl Script for Lines {
    fn hash(&self) -> u64 {
        1
    }
    fn advance(&self, cx: &mut Cx<'_>, _: Input) -> Step {
        cx.presenting(cx.session.state());
        Step::Prompt(Prompt::Line {
            speaker: SpeakerId(0),
            portrait: 0,
            text: &[],
            voice: None,
        })
    }
    fn restore_prompt(&self, _: StateId, _: StateId, _: (u16, u16)) -> Option<Prompt> {
        None
    }
}

impl Library for Lines {
    fn script(&self, _: DialogueId) -> Option<&dyn Script> {
        Some(self)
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

/// A dialogue by name, with the identity of each of its beats.
type Talk = (&'static str, &'static [u64]);

const SMITH: Talk = ("Smith", &[11, 12]);
const INN: Talk = ("Inn", &[21]);

fn memory(talks: &[Talk], vars: usize, signature: u64, moved: &[(&str, &str)]) -> Option<Memory> {
    let shape: Vec<(DialogueId, usize)> = talks
        .iter()
        .zip(0..)
        .map(|((_, beats), id)| (DialogueId(id), 2 * beats.len() + 1))
        .collect();
    let mut memory = Memory::new(vars, &shape).with_schema(signature);
    for ((name, beats), id) in talks.iter().zip(0..) {
        let points: Vec<(StateId, u64)> = (0..)
            .zip(*beats)
            .filter_map(|(beat, identity)| Some((StateId::of_beat(beat)?, *identity)))
            .collect();
        memory = memory.with_dialogue(DialogueId(id), name, &points).ok()?;
    }
    Some(memory.with_moved(moved))
}

fn see(memory: &mut Memory, dialogue: u32, beat: u32) -> Option<()> {
    let mut session = Session::new(DialogueId(dialogue), StateId::of_beat(beat)?);
    let mut actions = Vec::new();
    session
        .advance(&Lines, memory, &Nothing, &mut actions, Input::Continue)
        .ok()?;
    Some(())
}

/// The beats seen of each dialogue.
fn seen(memory: &Memory, talks: &[Talk]) -> Vec<Vec<u32>> {
    talks
        .iter()
        .zip(0..)
        .map(|((_, beats), id)| {
            (0_u32..)
                .take(beats.len())
                .filter(|beat| {
                    StateId::of_beat(*beat)
                        .is_some_and(|state| memory.visited(DialogueId(id), state))
                })
                .collect()
        })
        .collect()
}

/// Both lines of the smith and the one of the inn seen, and two counters.
fn saved() -> Option<Vec<u8>> {
    let mut memory = memory(&[SMITH, INN], 2, 1, &[])?;
    see(&mut memory, 0, 0)?;
    see(&mut memory, 0, 1)?;
    see(&mut memory, 1, 0)?;
    for (number, value) in [(0, 4), (1, 5)] {
        memory.declare(number, Value::Int(0)).ok()?;
        memory.set(number, Value::Int(value)).ok()?;
    }
    memory.to_bytes().ok()
}

#[test]
fn a_line_and_a_dialogue_added_at_the_front_move_no_mark() {
    check(|| {
        let bytes = saved()?;
        let talks = [("Gate", &[31][..]), ("Smith", &[99, 11, 12]), INN];
        let mut newer = memory(&talks, 3, 2, &[])?;
        newer.declare(2, Value::Int(8)).ok()?;
        assert_eq!(newer.restore(&Lines, &bytes), Ok(0));
        assert_eq!(seen(&newer, &talks), vec![vec![], vec![1, 2], vec![0]]);
        assert_eq!(newer.get(0), Ok(Value::Int(4)));
        assert_eq!(newer.get(1), Ok(Value::Int(5)));
        // A number the save does not have starts again.
        assert!(newer.get(2).is_err());
        Some(())
    });
}

#[test]
fn what_the_content_lost_is_dropped_and_counted() {
    check(|| {
        let bytes = saved()?;
        let talks = [("Smith", &[12][..])];
        let mut newer = memory(&talks, 1, 2, &[])?;
        // One line of the smith, the whole inn and one counter.
        assert_eq!(newer.restore(&Lines, &bytes), Ok(3));
        assert_eq!(seen(&newer, &talks), vec![vec![0]]);
        Some(())
    });
}

#[test]
fn a_renamed_dialogue_keeps_its_marks_when_a_row_says_so() {
    check(|| {
        let bytes = saved()?;
        let talks = [("Forge", &[11, 12][..]), INN];
        let mut newer = memory(&talks, 2, 2, &[("Smith", "Forge")])?;
        assert_eq!(newer.restore(&Lines, &bytes), Ok(0));
        assert_eq!(seen(&newer, &talks), vec![vec![0, 1], vec![0]]);
        let mut gone = memory(&talks, 2, 2, &[("Smith", "")])?;
        assert_eq!(gone.restore(&Lines, &bytes), Ok(2));
        assert_eq!(seen(&gone, &talks), vec![vec![], vec![0]]);
        Some(())
    });
}

/// The form before names: the marks by position under the signature of the dialogues.
fn signed_record(signature: u64) -> Option<Vec<u8>> {
    let mut writer = Writer::new(u32::from_le_bytes(*b"DLM1"), 3);
    writer.u64(signature);
    writer.u32(0);
    writer.u32(1);
    writer.u64(1 << 2);
    writer.finish().ok()
}

#[test]
fn a_signed_memory_is_taken_only_under_its_signature_and_rewritten_by_name() {
    check(|| {
        let old = signed_record(1)?;
        let mut other = memory(&[SMITH], 0, 2, &[])?;
        assert_eq!(other.restore(&Lines, &old), Err(SnapshotError::Content));
        let mut same = memory(&[SMITH], 0, 1, &[])?;
        assert_eq!(same.restore(&Lines, &old), Ok(0));
        let rewritten = same.to_bytes().ok()?;
        let talks = [INN, ("Smith", &[99, 11, 12][..])];
        let mut newer = memory(&talks, 0, 3, &[])?;
        assert_eq!(newer.restore(&Lines, &rewritten), Ok(0));
        assert_eq!(seen(&newer, &talks), vec![vec![], vec![2]]);
        Some(())
    });
}

#[test]
fn a_damaged_memory_changes_nothing_and_a_mark_with_no_identity_is_not_saved() {
    check(|| {
        let bytes = saved()?;
        let mut held = memory(&[SMITH, INN], 2, 1, &[])?;
        for at in 0..bytes.len() {
            let mut damaged = bytes.clone();
            *damaged.get_mut(at)? ^= 0x55;
            assert!(held.restore(&Lines, &damaged).is_err(), "{at}");
            assert!(held.restore(&Lines, bytes.get(..at)?).is_err(), "{at}");
        }
        assert_eq!(seen(&held, &[SMITH, INN]), vec![vec![], vec![]]);
        let mut unnamed = Memory::new(0, &[(DialogueId(0), 3)]);
        assert!(unnamed.to_bytes().is_ok());
        see(&mut unnamed, 0, 0)?;
        assert_eq!(unnamed.to_bytes(), Err(SnapshotError::Content));
        assert_eq!(unnamed.restore(&Lines, &bytes), Err(SnapshotError::Content));
        Some(())
    });
}
