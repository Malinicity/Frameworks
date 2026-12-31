//! Random ways: the same seed and visits give the same choices, a saved memory goes on with
//! the same sequence, and a turn that fails takes no visit.

use dialogue_core::run::Cx;
use dialogue_core::{
    Action, DialogueError, DialogueId, Flow, Input, Library, Memory, Prompt, ReadView, Script,
    Segment, Session, SpeakerId, StateId, Step,
};
use snapshot::Writer;

const HELLO: DialogueId = DialogueId(0);
static FIRST: [Segment; 1] = [Segment::Plain("Good day.")];
static SECOND: [Segment; 1] = [Segment::Plain("Well met.")];
static THIRD: [Segment; 1] = [Segment::Plain("Hail.")];
const WEIGHTS: [u32; 3] = [6, 3, 1];

/// A random point at state 0, then one line for each way.
struct Greeter {
    /// Whether the turn fails after the pick, as a turn that breaks a limit does.
    fails: bool,
}

impl Script for Greeter {
    fn hash(&self) -> u64 {
        1
    }
    fn advance(&self, cx: &mut Cx<'_>, _: Input) -> Step {
        if cx.session.state().0 != 0 {
            return Step::End;
        }
        let text: &'static [Segment] = match cx.pick(StateId(0), &WEIGHTS) {
            Ok(0) => &FIRST,
            Ok(1) => &SECOND,
            Ok(_) => &THIRD,
            Err(error) => return Step::Failed(error),
        };
        if self.fails {
            return Step::Failed(DialogueError::StepBudget);
        }
        cx.session.goto(StateId(2));
        cx.presenting(StateId(0));
        Step::Prompt(Prompt::Line {
            speaker: SpeakerId(1),
            portrait: 0,
            text,
            voice: None,
        })
    }
    fn restore_prompt(&self, _: StateId, _: StateId, _: (u16, u16)) -> Option<Prompt> {
        None
    }
}

struct Talks(Greeter);

impl Library for Talks {
    fn script(&self, id: DialogueId) -> Option<&dyn Script> {
        (id == HELLO).then_some(&self.0 as &dyn Script)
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
    fn quest_state(&self, _: u32) -> u8 {
        0
    }
    fn quest_ready(&self, _: u32) -> bool {
        false
    }
}

fn memory(seed: u64) -> Option<Memory> {
    let mut memory = Memory::new(0, &[(HELLO, 3)]).with_schema(3);
    memory.set_seed(seed);
    memory
        .with_dialogue(HELLO, "Greeter", &[(StateId(0), 9)])
        .ok()
}

fn greet(memory: &mut Memory, fails: bool) -> Result<Flow, DialogueError> {
    let mut session = Session::new(HELLO, StateId(0));
    let mut actions: Vec<Action> = Vec::new();
    let library = Talks(Greeter { fails });
    session.advance(&library, memory, &Nothing, &mut actions, Input::Continue)
}

fn said(memory: &mut Memory) -> Option<*const Segment> {
    match greet(memory, false) {
        Ok(Flow::Suspended(Prompt::Line { text, .. })) => Some(text.as_ptr()),
        _ => None,
    }
}

fn run(memory: &mut Memory, turns: usize) -> Vec<*const Segment> {
    (0..turns).filter_map(|_| said(memory)).collect()
}

#[test]
fn the_same_seed_gives_the_same_sequence_and_the_weights_are_kept() {
    let (Some(mut one), Some(mut two), Some(mut other)) = (memory(41), memory(41), memory(42))
    else {
        panic!("memory");
    };
    let first = run(&mut one, 200);
    assert_eq!(first.len(), 200);
    assert_eq!(first, run(&mut two, 200));
    assert_ne!(first, run(&mut other, 200));
    let Some(mut many) = memory(7) else {
        panic!("memory");
    };
    let many = run(&mut many, 10_000);
    let of = |text: &[Segment]| many.iter().filter(|at| **at == text.as_ptr()).count();
    let found = [of(&FIRST), of(&SECOND), of(&THIRD)];
    for (got, wanted) in found.into_iter().zip([6000, 3000, 1000]) {
        assert!(got.abs_diff(wanted) < 300, "{found:?}");
    }
}

#[test]
fn a_seed_takes_the_ways_it_always_has() {
    let Some(mut one) = memory(41) else {
        panic!("memory");
    };
    let ways = [FIRST.as_ptr(), SECOND.as_ptr(), THIRD.as_ptr()];
    let taken: Vec<usize> = run(&mut one, 24)
        .iter()
        .filter_map(|said| ways.iter().position(|way| way == said))
        .collect();
    assert_eq!(
        taken,
        [
            0, 0, 0, 0, 1, 0, 1, 1, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1
        ]
    );
}

#[test]
fn a_saved_memory_goes_on_with_the_same_choices() {
    let Some(mut played) = memory(5) else {
        panic!("memory");
    };
    run(&mut played, 13);
    let Ok(saved) = played.to_bytes() else {
        panic!("save");
    };
    let library = Talks(Greeter { fails: false });
    // A new game that has not set its seed yet.
    let Some(mut loaded) = memory(0) else {
        panic!("memory");
    };
    assert_eq!(loaded.restore(&library, &saved), Ok(0));
    assert_eq!(loaded.seed(), 5);
    assert_eq!(run(&mut loaded, 40), run(&mut played, 40));
}

#[test]
fn a_turn_that_fails_takes_no_visit() {
    let (Some(mut clean), Some(mut failed)) = (memory(5), memory(5)) else {
        panic!("memory");
    };
    assert!(greet(&mut failed, true).is_err());
    assert_eq!(run(&mut failed, 30), run(&mut clean, 30));
}

#[test]
fn a_record_without_a_seed_keeps_the_one_of_the_game_and_starts_its_visits() {
    // The form before: no seed and no count of random ways.
    let mut writer = Writer::new(u32::from_le_bytes(*b"DLM1"), 4);
    writer.u32(0);
    writer.u32(0);
    let (Ok(older), Some(mut memory), Some(mut fresh)) = (writer.finish(), memory(5), memory(5))
    else {
        panic!("setup");
    };
    run(&mut memory, 3);
    let library = Talks(Greeter { fails: false });
    assert_eq!(memory.restore(&library, &older), Ok(0));
    assert_eq!(memory.seed(), 5);
    assert_eq!(run(&mut memory, 20), run(&mut fresh, 20));
}
