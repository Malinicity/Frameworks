//! Two dialogues written the way the generator will write them: an enum of
//! suspension points and one `match`. The runtime around them is what is tested.

use dialogue_core::run::Cx;
use dialogue_core::session::{MAX_LOCALS, MAX_TEXTS};
use dialogue_core::{
    Action, Choice, ChoiceSet, ChoiceState, DialogueError, DialogueId, Flow, Input, Library,
    Memory, Prompt, ReadView, Script, Segment, Session, SpeakerId, StateId, Step, Value,
    ValueError, VarId,
};
use std::cell::Cell;

const INN: DialogueId = DialogueId(0);
const FAREWELL: DialogueId = DialogueId(1);
/// The signature of the keys that give the actions and conditions their meaning.
const MEANING: u64 = 0x6d65_616e;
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
    fn quest_ready(&self, _: u32) -> bool {
        false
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

    fn restore_prompt(&self, at: StateId, resume: StateId, masks: (u16, u16)) -> Option<Prompt> {
        match (at.0, resume.0) {
            (0, 1) if masks == (0, 0) => Some(say(&WELCOME)),
            (1, 2) => ChoiceSet::restored(&OPTIONS, masks.0, masks.1).map(Prompt::Choices),
            _ => None,
        }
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
    fn restore_prompt(&self, at: StateId, resume: StateId, masks: (u16, u16)) -> Option<Prompt> {
        (at.0 == 0 && resume.0 == 1 && masks == (0, 0)).then(|| say(&BYE))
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
    fn restore_prompt(&self, _: StateId, _: StateId, _: (u16, u16)) -> Option<Prompt> {
        None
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
    fn restore_prompt(&self, _: StateId, _: StateId, _: (u16, u16)) -> Option<Prompt> {
        None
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
    fn restore_prompt(&self, _: StateId, resume: StateId, masks: (u16, u16)) -> Option<Prompt> {
        (resume.0 == 1 && masks == (0, 0)).then(|| say(&LINE))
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
        (INN, 4, "Inn"),
        (FAREWELL, 2, "Farewell"),
        (RECURSE, 1, "Recurse"),
        (SPIN, 4, "Spin"),
        (CHATTER, 2, "Chatter"),
    ];
    let shape = sizes.map(|(id, states, _)| (id, states));
    let mut memory = Memory::new(4, &shape).with_schema(7);
    for (id, states, name) in sizes {
        let points: Vec<(StateId, u64)> = (0_u32..)
            .take(states)
            .map(|at| (StateId(at), at.into()))
            .collect();
        let Ok(named) = memory.clone().with_dialogue(id, name, &points) else {
            continue;
        };
        memory = named;
    }
    memory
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
        // The conversation is still the one that began it.
        assert_eq!(session.root(), INN);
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

/// A text refused for its variable keeps none of the places a session has for texts.
#[test]
fn a_refused_text_takes_no_place() {
    check(|| {
        let mut session = Session::new(CHATTER, StateId(0));
        let beyond = u8::try_from(MAX_LOCALS).ok()?;
        for _ in 0..MAX_TEXTS {
            assert_eq!(session.set_text(beyond, "lost"), Err(ValueError::Unknown));
        }
        session.set_text(0, "kept").ok()?;
        assert_eq!(session.text(0), Some("kept"));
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
        assert!(memory.visited(CHATTER, StateId(0)) && !memory.visited(CHATTER, StateId(1)));
        let bytes = memory.to_bytes().ok()?;
        let mut fresh = self::memory();
        fresh.declare(0, Value::Int(0)).ok()?;
        assert_eq!(fresh.restore(&library(), &bytes), Ok(0));
        assert!(fresh.visited(CHATTER, StateId(0)));
        assert_eq!(fresh.get(0), Ok(Value::Int(8)));
        let mut damaged = bytes.clone();
        if let Some(byte) = damaged.get_mut(30) {
            *byte ^= 1;
        }
        assert!(fresh.restore(&library(), &damaged).is_err());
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
        let bytes = session.to_bytes(&lib, MEANING).ok()?;
        let back = Session::from_bytes(&lib, MEANING, &bytes).ok()?;
        assert_eq!(
            (back.dialogue(), back.state(), back.depth()),
            (session.dialogue(), session.state(), 1)
        );
        assert_eq!(back.to_bytes(&lib, MEANING).ok()?, bytes);
        assert_eq!(back.history().count(), session.history().count());
        let changed = Book {
            inn: Inn { hash: 99 },
            spin: Spin(Cell::new(0)),
        };
        assert!(Session::from_bytes(&changed, MEANING, &bytes).is_err());
        // The same dialogues with other keys for their actions mean other things: refused.
        assert_eq!(
            Session::from_bytes(&lib, MEANING + 1, &bytes).err(),
            Some(dialogue_core::persist::RestoreError::Meaning)
        );
        assert_eq!(
            session.to_bytes(&lib, 0).err(),
            Some(dialogue_core::persist::RestoreError::Meaning)
        );
        Some(())
    });
}

/// Queues `count` actions in one turn and ends.
struct Flood(usize);

impl Script for Flood {
    fn hash(&self) -> u64 {
        6
    }

    fn advance(&self, cx: &mut Cx<'_>, _: Input) -> Step {
        for tag in (0..).take(self.0) {
            if !cx.act(Action::AddTag(tag)) {
                return Step::Failed(DialogueError::ActionLimit);
            }
        }
        Step::End
    }

    fn restore_prompt(&self, _: StateId, _: StateId, _: (u16, u16)) -> Option<Prompt> {
        None
    }
}

/// Counts, then fails: what the turn changed must not stay.
struct Counts;

impl Script for Counts {
    fn hash(&self) -> u64 {
        7
    }

    fn advance(&self, cx: &mut Cx<'_>, _: Input) -> Step {
        if cx.memory.declare(0, Value::Int(0)).is_err() || cx.memory.set(0, Value::Int(5)).is_err()
        {
            return Step::End;
        }
        cx.act(Action::SendEvent(1));
        Step::Failed(DialogueError::CounterOverflow)
    }

    fn restore_prompt(&self, _: StateId, _: StateId, _: (u16, u16)) -> Option<Prompt> {
        None
    }
}

struct Only<'a>(&'a dyn Script);

impl Library for Only<'_> {
    fn script(&self, id: DialogueId) -> Option<&dyn Script> {
        (id == DialogueId(0)).then_some(self.0)
    }
}

fn turn(
    script: &dyn Script,
    memory: &mut Memory,
    actions: &mut Vec<Action>,
) -> (Session, Result<Flow, DialogueError>) {
    let view = Stub {
        gold: 0,
        secret: false,
    };
    let mut session = Session::new(DialogueId(0), StateId(0));
    let result = session.advance(&Only(script), memory, &view, actions, Input::Continue);
    (session, result)
}

#[test]
fn a_full_queue_arrives_and_one_more_fails_whole() {
    let mut memory = Memory::new(1, &[(DialogueId(0), 1)]);
    let mut actions = Vec::new();
    let (session, result) = turn(&Flood(64), &mut memory, &mut actions);
    assert_eq!(result, Ok(Flow::Ended));
    assert_eq!((actions.len(), session.is_over()), (64, true));
    let in_order: Vec<_> = (0..64).map(Action::AddTag).collect();
    assert_eq!(actions, in_order, "each arrives once, as it was asked");
    let mut actions = vec![Action::PlayCue(3)];
    let (session, result) = turn(&Flood(65), &mut memory, &mut actions);
    assert_eq!(result, Err(DialogueError::ActionLimit));
    // The turn is dropped: the action of an earlier turn stays, none of this one does.
    assert_eq!(actions, [Action::PlayCue(3)]);
    assert!(session.is_over());
}

#[test]
fn a_failed_turn_leaves_no_variable_changed() {
    let mut memory = Memory::new(1, &[(DialogueId(0), 1)]);
    let mut actions = Vec::new();
    let (_, result) = turn(&Counts, &mut memory, &mut actions);
    assert_eq!(result, Err(DialogueError::CounterOverflow));
    assert!(actions.is_empty());
    assert_eq!(memory.get(0), Ok(Value::Int(0)));
}

#[test]
fn a_save_keeps_the_prompt_and_each_wrong_input_is_refused() {
    check(|| {
        let mut memory = memory();
        let view = Stub {
            gold: 0,
            secret: false,
        };
        let mut session = Session::new(INN, StateId(0));
        run(&mut session, &mut memory, &view, Input::Continue)?;
        let line = Session::from_bytes(
            &library(),
            MEANING,
            &session.to_bytes(&library(), MEANING).ok()?,
        )
        .ok()?;
        assert_eq!(line.prompt(), session.prompt());
        run(&mut session, &mut memory, &view, Input::Continue)?;
        let bytes = session.to_bytes(&library(), MEANING).ok()?;
        let mut loaded = Session::from_bytes(&library(), MEANING, &bytes).ok()?;
        let held = loaded.prompt();
        assert_eq!(held, session.prompt());
        assert_eq!(choices(Flow::Suspended(held?))?.masks(), (0b100, 0b010));
        assert_eq!(
            reply(&mut loaded, &mut memory, &view, Input::Continue),
            Err(DialogueError::UnexpectedInput)
        );
        assert_eq!(
            reply(
                &mut loaded,
                &mut memory,
                &view,
                Input::Text(String::from("hi"))
            ),
            Err(DialogueError::UnexpectedInput)
        );
        assert_eq!(
            reply(&mut loaded, &mut memory, &view, Input::Event(3)),
            Err(DialogueError::UnexpectedInput)
        );
        assert_eq!(
            reply(&mut loaded, &mut memory, &view, Input::Choose(0)),
            Err(DialogueError::BadChoice)
        );
        assert_eq!(
            reply(&mut loaded, &mut memory, &view, Input::Choose(1)),
            Err(DialogueError::BadChoice)
        );
        assert_eq!(loaded.prompt(), held);
        assert!(reply(&mut loaded, &mut memory, &view, Input::Choose(2)).is_ok());
        Some(())
    });
}

fn reply(
    session: &mut Session,
    memory: &mut Memory,
    view: &Stub,
    input: Input,
) -> Result<Flow, DialogueError> {
    session.advance(&library(), memory, view, &mut Vec::new(), input)
}

/// An earlier form of record does not say which line was on screen, and a
/// record that names a text it does not hold or waits at no prompt is damaged.
#[test]
fn a_record_that_cannot_say_what_was_on_screen_is_refused() {
    use dialogue_core::persist::RestoreError;
    use snapshot::SnapshotError;
    check(|| {
        let mut memory = memory();
        let view = Stub {
            gold: 0,
            secret: false,
        };
        let mut shown = Session::new(CHATTER, StateId(0));
        run(&mut shown, &mut memory, &view, Input::Continue)?;
        let mut old = shown.to_bytes(&library(), MEANING).ok()?;
        // The version of the header: its checksum covers the body only.
        *old.get_mut(8)? = 1;
        assert_eq!(
            Session::from_bytes(&library(), MEANING, &old).err(),
            Some(RestoreError::Snapshot(SnapshotError::Version))
        );
        let mut lost = shown.clone();
        lost.declare(0, Value::Text(3)).ok()?;
        let adrift = Session::new(CHATTER, StateId(5));
        for session in [lost, adrift] {
            let bytes = session.to_bytes(&library(), MEANING).ok()?;
            assert_eq!(
                Session::from_bytes(&library(), MEANING, &bytes).err(),
                Some(RestoreError::Snapshot(SnapshotError::Invalid))
            );
        }
        Some(())
    });
}

/// Trades, then shows the line that says it happened.
struct Barter(bool);

impl Script for Barter {
    fn hash(&self) -> u64 {
        8
    }

    fn advance(&self, cx: &mut Cx<'_>, _: Input) -> Step {
        let trade = Action::Trade {
            key: 0,
            count: 2,
            give: 1,
            units: 1,
        };
        if !cx.act(trade) {
            return Step::Failed(DialogueError::ActionLimit);
        }
        if self.0 && !cx.act(Action::PlayCue(1)) {
            return Step::Failed(DialogueError::ActionLimit);
        }
        cx.presenting(StateId(1));
        Step::Prompt(say(&LINE))
    }

    fn restore_prompt(&self, _: StateId, _: StateId, _: (u16, u16)) -> Option<Prompt> {
        None
    }
}

/// A trade is alone in its run: nothing joins it, before or after.
#[test]
fn a_trade_is_alone_in_its_run() {
    let mut memory = Memory::new(1, &[(DialogueId(0), 2)]);
    let mut actions = Vec::new();
    let (_, result) = turn(&Barter(true), &mut memory, &mut actions);
    assert_eq!(result, Err(DialogueError::ActionLimit));
    assert!(actions.is_empty());
}

/// The line that shows the result of a trade counts as seen once the trade is made, and not before.
#[test]
fn the_line_after_a_trade_is_recorded_only_when_it_is_settled() {
    let mut memory = Memory::new(1, &[(DialogueId(0), 2)]);
    let mut actions = Vec::new();
    let (mut made, result) = turn(&Barter(false), &mut memory, &mut actions);
    assert!(matches!(result, Ok(Flow::Suspended(_))));
    assert_eq!(actions.len(), 1);
    // The script presents its line from state 1 and leaves the session at state 0.
    assert!(!memory.visited(DialogueId(0), StateId(1)));
    assert_eq!(made.history().count(), 0);
    made.settle(&mut memory);
    assert!(memory.visited(DialogueId(0), StateId(1)));
    assert!(!memory.visited(DialogueId(0), made.state()));
    assert_eq!(made.history().count(), 1);
    // Settling twice records nothing more.
    made.settle(&mut memory);
    assert_eq!(made.history().count(), 1);
    // A refused trade closes the conversation without recording anything.
    let mut memory = Memory::new(1, &[(DialogueId(0), 2)]);
    let (mut refused, _) = turn(&Barter(false), &mut memory, &mut Vec::new());
    refused.refuse();
    refused.settle(&mut memory);
    assert!(refused.is_over() && refused.prompt().is_none());
    assert_eq!(refused.history().count(), 0);
    assert!(!memory.visited(DialogueId(0), StateId(1)));
}

/// A memory is kept by the names of its dialogues, so their signature does not bind it.
#[test]
fn a_memory_is_bound_to_names_and_not_to_the_signature() {
    let sizes = [(DialogueId(0), 2)];
    let make = |schema| {
        let memory = Memory::new(1, &sizes).with_schema(schema);
        memory.with_dialogue(DialogueId(0), "Inn", &[(StateId(0), 1)])
    };
    check(|| {
        let bytes = make(3).ok()?.to_bytes().ok()?;
        for schema in [3, 4, 0] {
            assert_eq!(make(schema).ok()?.restore(&library(), &bytes), Ok(0));
        }
        Some(())
    });
}

/// Two lines that lead to one place.
struct Fork;

impl Script for Fork {
    fn hash(&self) -> u64 {
        9
    }
    fn restore_prompt(&self, at: StateId, resume: StateId, masks: (u16, u16)) -> Option<Prompt> {
        (at.0.is_multiple_of(2) && resume.0 == 4 && masks == (0, 0)).then(|| say(&LINE))
    }
    fn advance(&self, _: &mut Cx<'_>, _: Input) -> Step {
        Step::Return
    }
}

impl Library for Fork {
    fn script(&self, id: DialogueId) -> Option<&dyn Script> {
        (id == DialogueId(0)).then_some(self as &dyn Script)
    }
}

/// An earlier mark where two lines led says one of them was seen and not which: it is
/// dropped, never read as either of them or as the point it names.
#[test]
fn an_earlier_mark_that_could_be_either_of_two_lines_is_dropped() {
    let mut writer = snapshot::Writer::new(u32::from_le_bytes(*b"DLM1"), 2);
    writer.u64(3);
    writer.u32(0);
    writer.u32(1);
    writer.u64(1 << 4);
    let mut taken = Memory::new(0, &[(DialogueId(0), 5)]).with_schema(3);
    let old = writer.finish().ok();
    let dropped = old.and_then(|old| taken.restore(&Fork, &old).ok());
    assert_eq!(dropped, Some(1));
    assert!((0..5).all(|state| !taken.visited(DialogueId(0), StateId(state))));
}

/// What has been seen is what was on screen, not the point it leads to.
#[test]
fn a_beat_is_seen_at_the_point_that_presents_it() {
    check(|| {
        let mut memory = memory();
        let view = Stub {
            gold: 9,
            secret: false,
        };
        let mut session = Session::new(INN, StateId(0));
        run(&mut session, &mut memory, &view, Input::Continue)?;
        assert!(memory.visited(INN, StateId(0)));
        assert!(
            !memory.visited(INN, StateId(1)),
            "the answers are not on screen yet"
        );
        run(&mut session, &mut memory, &view, Input::Continue)?;
        assert!(memory.visited(INN, StateId(1)));
        assert!(
            !memory.visited(INN, StateId(2)),
            "no answer was presented here"
        );
        // Beats as the editor numbers them: beat 0 is presented from point 0, beat 1 from point 2.
        assert_eq!(StateId::of_beat(0), Some(StateId(0)));
        assert_eq!(StateId::of_beat(1), Some(StateId(2)));
        assert_eq!(StateId::of_beat(u32::MAX), None);
        Some(())
    });
}
