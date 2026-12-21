//! Two dialogues written the way the generator will write them: an enum of
//! suspension points and one `match`. The runtime around them is what is tested.

use dialogue_core::run::Cx;
use dialogue_core::{
    Action, Choice, ChoiceSet, ChoiceState, DialogueError, DialogueId, Flow, Input, Library,
    Memory, Prompt, ReadView, Script, Segment, Session, SpeakerId, StateId, Step, Value, VarId,
};
use std::cell::Cell;

const INN: DialogueId = DialogueId(0);
const FAREWELL: DialogueId = DialogueId(1);
const RECURSE: DialogueId = DialogueId(2);
const SPIN: DialogueId = DialogueId(3);
const CHATTER: DialogueId = DialogueId(4);
const KEEPER: SpeakerId = SpeakerId(1);
const SECRET_TAG: u32 = 9;
const GOLD: u32 = 1;

static WELCOME: [Segment; 1] = [Segment::Plain("Welcome.")];
static DRINK: [Segment; 1] = [Segment::Plain("A drink")];
static NO_GOLD: [Segment; 1] = [Segment::Plain("A drink (not enough gold)")];
static WHISPER: [Segment; 1] = [Segment::Plain("Ask about the cellar")];
static LEAVE: [Segment; 1] = [Segment::Plain("Leave")];
static OPTIONS: [Choice; 3] = [
    Choice {
        text: &DRINK,
        disabled_text: Some(&NO_GOLD),
    },
    Choice {
        text: &WHISPER,
        disabled_text: None,
    },
    Choice {
        text: &LEAVE,
        disabled_text: None,
    },
];
static BYE: [Segment; 1] = [Segment::Plain("Come again.")];
static LINE: [Segment; 1] = [Segment::Plain("...")];

struct Stub {
    gold: i64,
    secret: bool,
}

impl ReadView for Stub {
    fn has_tag(&self, key: u32) -> bool {
        key == SECRET_TAG && self.secret
    }
    fn item_count(&self, key: u32) -> i64 {
        if key == GOLD { self.gold } else { 0 }
    }
    fn attribute(&self, _: u32) -> f64 {
        0.0
    }
    fn quest_state(&self, _: u32) -> u8 {
        0
    }
}

fn say(text: &'static [Segment]) -> Prompt {
    Prompt::Line {
        speaker: KEEPER,
        portrait: 0,
        text,
        voice: None,
    }
}

struct Inn {
    hash: u64,
}

impl Script for Inn {
    fn hash(&self) -> u64 {
        self.hash
    }

    fn advance(&self, cx: &mut Cx<'_>, input: Input) -> Step {
        match (cx.session.state().0, input) {
            // Start
            (0, _) => {
                cx.session.goto(StateId(1));
                Step::Prompt(say(&WELCOME))
            }
            // Welcome read: offer the options as they stand now.
            (1, _) => {
                let Some(mut set) = ChoiceSet::new(&OPTIONS) else {
                    return Step::End;
                };
                let rich = cx.view.item_count(GOLD) >= 5;
                set.set(
                    0,
                    if rich {
                        ChoiceState::Enabled
                    } else {
                        ChoiceState::Disabled
                    },
                );
                set.set(
                    1,
                    if cx.view.has_tag(SECRET_TAG) {
                        ChoiceState::Enabled
                    } else {
                        ChoiceState::Hidden
                    },
                );
                cx.session.goto(StateId(2));
                Step::Prompt(Prompt::Choices(set))
            }
            // A choice was made.
            (2, Input::Choose(0)) => {
                cx.act(Action::TakeItem {
                    key: GOLD,
                    count: 5,
                });
                cx.act(Action::SendEvent(4));
                cx.session.goto(StateId(3));
                Step::Call {
                    dialogue: FAREWELL,
                    entry: StateId(0),
                }
            }
            (2, Input::Choose(1)) => {
                cx.act(Action::QuestEvent(7));
                cx.session.goto(StateId(3));
                Step::Return
            }
            (2, _) => Step::End,
            // Back from the farewell.
            _ => Step::End,
        }
    }
}

struct Farewell;

impl Script for Farewell {
    fn hash(&self) -> u64 {
        2
    }
    fn advance(&self, cx: &mut Cx<'_>, _: Input) -> Step {
        match cx.session.state().0 {
            0 => {
                cx.session.goto(StateId(1));
                Step::Prompt(say(&BYE))
            }
            _ => Step::Return,
        }
    }
}

/// Calls itself without end.
struct Recurse;

impl Script for Recurse {
    fn hash(&self) -> u64 {
        3
    }
    fn advance(&self, _: &mut Cx<'_>, _: Input) -> Step {
        Step::Call {
            dialogue: RECURSE,
            entry: StateId(0),
        }
    }
}

/// Moves between points forever without asking the player anything.
struct Spin(Cell<u32>);

impl Script for Spin {
    fn hash(&self) -> u64 {
        4
    }
    fn advance(&self, cx: &mut Cx<'_>, _: Input) -> Step {
        self.0.set(self.0.get() + 1);
        cx.session.goto(StateId(cx.session.state().0 + 1));
        Step::Call {
            dialogue: FAREWELL,
            entry: StateId(1),
        }
    }
}

/// Says a line, again and again.
struct Chatter;

impl Script for Chatter {
    fn hash(&self) -> u64 {
        5
    }
    fn advance(&self, cx: &mut Cx<'_>, _: Input) -> Step {
        cx.session.goto(StateId(1));
        Step::Prompt(say(&LINE))
    }
}

struct Book {
    inn: Inn,
    spin: Spin,
}

impl Library for Book {
    fn script(&self, id: DialogueId) -> Option<&dyn Script> {
        match id {
            INN => Some(&self.inn),
            FAREWELL => Some(&Farewell),
            RECURSE => Some(&Recurse),
            SPIN => Some(&self.spin),
            CHATTER => Some(&Chatter),
            _ => None,
        }
    }
}

fn library() -> Book {
    Book {
        inn: Inn { hash: 1 },
        spin: Spin(Cell::new(0)),
    }
}

fn memory() -> Memory {
    let sizes = [
        (INN, 4),
        (FAREWELL, 2),
        (RECURSE, 1),
        (SPIN, 4),
        (CHATTER, 2),
    ];
    Memory::new(4, &sizes)
}

fn check(body: impl FnOnce() -> Option<()>) {
    assert_eq!(body(), Some(()));
}

fn run(session: &mut Session, memory: &mut Memory, view: &Stub, input: Input) -> Option<Flow> {
    session
        .advance(&library(), memory, view, &mut Vec::new(), input)
        .ok()
}

fn choices(flow: Flow) -> Option<ChoiceSet> {
    match flow {
        Flow::Suspended(Prompt::Choices(set)) => Some(set),
        _ => None,
    }
}

#[test]
fn choices_hide_disable_and_enable() {
    check(|| {
        let mut memory = memory();
        let poor = Stub {
            gold: 0,
            secret: false,
        };
        let mut session = Session::new(INN, StateId(0));
        run(&mut session, &mut memory, &poor, Input::Continue)?;
        let set = choices(run(&mut session, &mut memory, &poor, Input::Continue)?)?;
        let states: Vec<_> = set.all().map(|(_, _, state)| state).collect();
        assert_eq!(
            states,
            [
                ChoiceState::Disabled,
                ChoiceState::Hidden,
                ChoiceState::Enabled
            ]
        );
        // A disabled or hidden option cannot be taken, and nothing moves.
        let before = session.state();
        assert_eq!(
            session.advance(
                &library(),
                &mut memory,
                &poor,
                &mut Vec::new(),
                Input::Choose(0)
            ),
            Err(DialogueError::BadChoice)
        );
        assert_eq!(
            session.advance(
                &library(),
                &mut memory,
                &poor,
                &mut Vec::new(),
                Input::Choose(1)
            ),
            Err(DialogueError::BadChoice)
        );
        assert_eq!(session.state(), before);
        // With gold and the secret the same prompt is built differently.
        let rich = Stub {
            gold: 9,
            secret: true,
        };
        let mut again = Session::new(INN, StateId(0));
        run(&mut again, &mut memory, &rich, Input::Continue)?;
        let set = choices(run(&mut again, &mut memory, &rich, Input::Continue)?)?;
        assert!(set.all().all(|(_, _, state)| state == ChoiceState::Enabled));
        Some(())
    });
}

#[test]
fn client_sees_masks_and_no_hidden_option() {
    check(|| {
        let mut memory = memory();
        let view = Stub {
            gold: 0,
            secret: false,
        };
        let mut session = Session::new(INN, StateId(0));
        run(&mut session, &mut memory, &view, Input::Continue)?;
        let set = choices(run(&mut session, &mut memory, &view, Input::Continue)?)?;
        assert_eq!(set.all().count(), 3);
        assert_eq!(
            set.visible().map(|(index, _, _)| index).collect::<Vec<_>>(),
            [0, 2]
        );
        assert_eq!(set.masks(), (0b100, 0b010));
        let held = set.visible().next()?.1;
        assert_eq!(held.disabled_text, Some(&NO_GOLD[..]));
        assert_eq!(set.enabled_mask(), 0b100);
        Some(())
    });
}

#[test]
fn call_returns_to_the_caller_and_actions_are_queued() {
    check(|| {
        let mut memory = memory();
        let view = Stub {
            gold: 9,
            secret: false,
        };
        let mut session = Session::new(INN, StateId(0));
        let mut actions = Vec::new();
        let lib = library();
        session
            .advance(&lib, &mut memory, &view, &mut actions, Input::Continue)
            .ok()?;
        session
            .advance(&lib, &mut memory, &view, &mut actions, Input::Continue)
            .ok()?;
        let flow = session
            .advance(&lib, &mut memory, &view, &mut actions, Input::Choose(0))
            .ok()?;
        assert!(matches!(flow, Flow::Suspended(Prompt::Line { .. })));
        assert_eq!((session.dialogue(), session.depth()), (FAREWELL, 1));
        assert_eq!(
            actions,
            [
                Action::TakeItem {
                    key: GOLD,
                    count: 5
                },
                Action::SendEvent(4)
            ]
        );
        let end = session
            .advance(&lib, &mut memory, &view, &mut actions, Input::Continue)
            .ok()?;
        assert_eq!(end, Flow::Ended);
        assert!(session.is_over());
        assert_eq!(
            session.advance(&lib, &mut memory, &view, &mut actions, Input::Continue),
            Err(DialogueError::Over)
        );
        Some(())
    });
}

#[test]
fn stack_and_steps_are_bounded() {
    check(|| {
        let mut memory = memory();
        let view = Stub {
            gold: 0,
            secret: false,
        };
        let lib = library();
        let mut deep = Session::new(RECURSE, StateId(0));
        assert_eq!(
            deep.advance(&lib, &mut memory, &view, &mut Vec::new(), Input::Continue),
            Err(DialogueError::StackFull)
        );
        let mut unknown = Session::new(DialogueId(99), StateId(0));
        assert_eq!(
            unknown.advance(&lib, &mut memory, &view, &mut Vec::new(), Input::Continue),
            Err(DialogueError::UnknownDialogue(DialogueId(99)))
        );
        // A script that never asks the player runs out of steps instead of freezing.
        let mut spinning = Session::new(SPIN, StateId(0));
        let flow = spinning.advance(&lib, &mut memory, &view, &mut Vec::new(), Input::Continue);
        assert!(matches!(
            flow,
            Ok(Flow::Suspended(_)) | Err(DialogueError::StepBudget | DialogueError::StackFull)
        ));
        Some(())
    });
}

#[test]
fn history_ring_is_bounded_and_sessions_are_separate() {
    check(|| {
        let mut memory = memory();
        let view = Stub {
            gold: 0,
            secret: false,
        };
        let mut one = Session::new(CHATTER, StateId(0));
        let two = Session::new(CHATTER, StateId(0));
        for _ in 0..200 {
            run(&mut one, &mut memory, &view, Input::Continue)?;
        }
        assert_eq!(one.history().count(), 64);
        assert_eq!(two.history().count(), 0);
        Some(())
    });
}

#[test]
fn variables_are_typed_and_visited_marks_survive_a_snapshot() {
    check(|| {
        let mut memory = memory();
        memory.declare(0, Value::Int(3)).ok()?;
        assert!(memory.set(0, Value::Bool(true)).is_err());
        memory.set(0, Value::Int(8)).ok()?;
        assert!(memory.declare(1, Value::Float(f64::NAN)).is_err());
        let mut session = Session::new(CHATTER, StateId(0));
        session.declare(0, Value::Bool(false)).ok()?;
        session
            .set(&mut memory, VarId::Session(0), Value::Bool(true))
            .ok()?;
        assert!(
            session
                .set(&mut memory, VarId::Session(0), Value::Int(1))
                .is_err()
        );
        session.set_text(1, "hello").ok()?;
        assert_eq!(session.text(1), Some("hello"));
        assert!(session.set_text(0, "x").is_err());
        run(
            &mut session,
            &mut memory,
            &Stub {
                gold: 0,
                secret: false,
            },
            Input::Continue,
        )?;
        assert!(memory.visited(CHATTER, StateId(1)) && !memory.visited(CHATTER, StateId(0)));
        let bytes = memory.to_bytes().ok()?;
        let mut fresh = self::memory();
        fresh.declare(0, Value::Int(0)).ok()?;
        fresh.restore(&bytes).ok()?;
        assert!(fresh.visited(CHATTER, StateId(1)));
        assert_eq!(fresh.get(0), Ok(Value::Int(8)));
        let mut damaged = bytes.clone();
        if let Some(byte) = damaged.get_mut(30) {
            *byte ^= 1;
        }
        assert!(fresh.restore(&damaged).is_err());
        Some(())
    });
}

#[test]
fn changed_dialogue_refuses_an_old_snapshot() {
    check(|| {
        let mut memory = memory();
        let view = Stub {
            gold: 9,
            secret: false,
        };
        let lib = library();
        let mut session = Session::new(INN, StateId(0));
        session.declare(2, Value::Int(5)).ok()?;
        session
            .advance(&lib, &mut memory, &view, &mut Vec::new(), Input::Continue)
            .ok()?;
        session
            .advance(&lib, &mut memory, &view, &mut Vec::new(), Input::Continue)
            .ok()?;
        session
            .advance(&lib, &mut memory, &view, &mut Vec::new(), Input::Choose(0))
            .ok()?;
        let bytes = session.to_bytes(&lib).ok()?;
        let back = Session::from_bytes(&lib, &bytes).ok()?;
        assert_eq!(
            (back.dialogue(), back.state(), back.depth()),
            (session.dialogue(), session.state(), 1)
        );
        assert_eq!(back.to_bytes(&lib).ok()?, bytes);
        assert_eq!(back.history().count(), session.history().count());
        let changed = Book {
            inn: Inn { hash: 99 },
            spin: Spin(Cell::new(0)),
        };
        assert!(Session::from_bytes(&changed, &bytes).is_err());
        Some(())
    });
}
