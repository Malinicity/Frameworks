//! A branching dialogue the compiler writes, compiled and run. The text is
//! kept in `compiler/tests/golden`, where the compiler test holds it to what
//! is written.

use dialogue_core::{
    Action, DialogueError, Flow, Input, Memory, Prompt, ReadView, Segment, Session, StateId,
};

#[allow(dead_code)]
mod branches {
    include!("../../compiler/tests/golden/branches.rs");
}

/// The tags held, one bit each, and how many of every item there are.
struct Holder {
    tags: u32,
    items: i64,
}

impl ReadView for Holder {
    fn has_tag(&self, key: u32) -> bool {
        self.tags & (1 << key) != 0
    }
    fn item_count(&self, _: u32) -> i64 {
        self.items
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

struct Talk {
    session: Session,
    memory: Memory,
    actions: Vec<Action>,
}

impl Talk {
    fn new() -> Self {
        Self {
            session: Session::new(branches::GIFT, StateId(0)),
            memory: Memory::new(1, &[(branches::GIFT, branches::GIFT_STATES)]),
            actions: Vec::new(),
        }
    }

    fn give(&mut self, view: &Holder, input: Input) -> Result<Flow, DialogueError> {
        self.session.advance(
            &branches::Dialogues,
            &mut self.memory,
            view,
            &mut self.actions,
            input,
        )
    }
}

fn line(flow: Result<Flow, DialogueError>) -> Option<&'static str> {
    let Ok(Flow::Suspended(Prompt::Line { text, .. })) = flow else {
        return None;
    };
    match text {
        [Segment::Plain(said)] => Some(said),
        _ => None,
    }
}

/// How many answers are on screen.
fn answers(flow: Result<Flow, DialogueError>) -> Option<usize> {
    match flow {
        Ok(Flow::Suspended(Prompt::Choices(set))) => Some(set.visible().count()),
        _ => None,
    }
}

#[test]
fn without_the_flag_it_says_its_lines_sets_it_and_gives_the_item() {
    let view = Holder { tags: 0, items: 0 };
    let mut talk = Talk::new();
    assert_eq!(line(talk.give(&view, Input::Continue)), Some("Take this."));
    assert!(talk.actions.is_empty(), "nothing before the line is read");
    assert_eq!(talk.give(&view, Input::Continue), Ok(Flow::Ended));
    assert_eq!(
        talk.actions,
        [Action::AddTag(0), Action::GiveItem { key: 1, count: 1 }]
    );
}

#[test]
fn with_the_flag_it_says_the_other_lines_and_does_nothing() {
    let view = Holder {
        tags: 0b101,
        items: 1,
    };
    let mut talk = Talk::new();
    let first = line(talk.give(&view, Input::Continue));
    assert_eq!(first, Some("You have it already."));
    assert_eq!(answers(talk.give(&view, Input::Continue)), Some(2));
    assert_eq!(talk.give(&view, Input::Choose(1)), Ok(Flow::Ended));
    assert!(talk.actions.is_empty());
}

#[test]
fn each_branch_reads_the_game_when_it_is_reached() {
    let held = Holder {
        tags: 0b001,
        items: 0,
    };
    let mut talk = Talk::new();
    assert!(line(talk.give(&held, Input::Continue)).is_some());
    // The item is gone by now: the second branch ends the conversation.
    assert_eq!(talk.give(&held, Input::Continue), Ok(Flow::Ended));
}

#[test]
fn an_answer_shown_by_a_tag_is_hidden_without_it() {
    let view = Holder {
        tags: 0b001,
        items: 1,
    };
    let mut talk = Talk::new();
    assert!(line(talk.give(&view, Input::Continue)).is_some());
    assert_eq!(answers(talk.give(&view, Input::Continue)), Some(1));
}
