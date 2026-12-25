// The content of the document, as written by the compiler. Do not edit.

use dialogue_core::run::Cx;
use dialogue_core::{DialogueId, Input, Library, Prompt, Script, Segment, SpeakerId, StateId, Step};

const _: () = assert!(64 == dialogue_core::run::MAX_ACTIONS);

pub const SMITH: DialogueId = DialogueId(0);
pub const SMITH_STATES: usize = 3;

static T0_0: [Segment; 1] = [Segment::Plain("Two keys for an errand.")];
struct Smith;

impl Script for Smith {
    fn hash(&self) -> u64 {
        0xe0725d30f2211a69
    }

    fn advance(&self, cx: &mut Cx<'_>, _input: Input) -> Step {
        match cx.session.state().0 {
                0 => {
                    cx.session.goto(StateId(2));
                    cx.presenting(StateId(0));
                    Step::Prompt(Prompt::Line {
                        speaker: SpeakerId(1),
                        portrait: 0,
                        text: &T0_0,
                        voice: None,
                    })
                }
                2 => Step::Return,
                _ => Step::End,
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
            _ => None,
        }
    }
}

pub struct Dialogues;

impl Library for Dialogues {
    fn script(&self, id: DialogueId) -> Option<&dyn Script> {
        match id {
            SMITH => Some(&Smith as &dyn Script),
            _ => None,
        }
    }
}

pub mod tree_stall {
    use dialogue_core::Action;
    use states_core::{Board, Compiled, Derived, Duty, EventId, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, Status, TreeCode, Value};

const P1: &[StateId] = &[StateId(0), StateId(1)];
const P2: &[StateId] = &[StateId(0), StateId(2)];
const P3: &[StateId] = &[StateId(0), StateId(3)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Stall"
    }

    fn hash(&self) -> u64 {
        121272843246277470
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Stall", "Greet", "Pay", "Shut"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &["Again"]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn variables(&self) -> &'static [(&'static str, Value)] {
        &[("keys", Value::Number(0.0_f64))]
    }

    fn derived(&self) -> &'static [(u16, Derived)] {
        &[(0, Derived::Items(0))]
    }

    fn conditions_read(&self) -> Reads {
        Reads {
            items: false,
            quests: false,
        }
    }

    fn held(&self, state: StateId) -> &'static [u16] {
        let _ = state;
        &[]
    }

    fn path(&self, leaf: StateId) -> Option<&'static [StateId]> {
        match leaf.0 {
            1 => Some(P1),
            2 => Some(P2),
            3 => Some(P3),
            _ => None,
        }
    }

    fn start(
        &self,
        select: &mut Selection<'_, Compiled>,
        facts: &Facts<'_>,
    ) -> Option<Move<StateId>> {
        into_0(facts).and_then(|path| select.go(path, 0))
    }

    fn transition(
        &self,
        priority: Priority,
        select: &mut Selection<'_, Compiled>,
        facts: &Facts<'_>,
    ) -> Option<Move<StateId>> {
        match (select.leaf()?.0, priority) {
            (1, Priority::Normal) => rules_1_normal(select, facts),
            (2, Priority::Normal) => rules_2_normal(select, facts),
            (3, Priority::Normal) => rules_3_normal(select, facts),
            _ => None,
        }
    }

    fn tasks(&self, state: StateId) -> usize {
        match state.0 {
            1 => 1,
            2 => 3,
            _ => 0,
        }
    }

    fn duty(&self, state: StateId, task: u8) -> Option<Duty> {
        match (state.0, task) {
            (1, 0) => Some(Duty::Talk("Smith")),
            (2, 0) => Some(Duty::Act(Action::GiveItem { key: 0, count: 2 })),
            (2, 1) => Some(Duty::Act(Action::StartQuest(0))),
            (2, 2) => Some(Duty::Act(Action::TakeItem { key: 0, count: 99 })),
            _ => None,
        }
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state);
        match state.0 {
            1 => {
                board.open_duty(StateId(1), 0);
            },
            2 => {
                board.open_duty(StateId(2), 0);
                board.open_duty(StateId(2), 1);
                board.open_duty(StateId(2), 2);
            },
            _ => {},
        }
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        match state.0 {
            1 => {
                let said = board.status(StateId(1), 0);
                level.required(0, || said);
            },
            2 => {
                let said = board.status(StateId(2), 0);
                level.required(0, || said);
                let said = board.status(StateId(2), 1);
                level.required(1, || said);
                let said = board.status(StateId(2), 2);
                level.optional(2, || said);
            },
            _ => {},
        }
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts).or_else(|| into_2(facts)).or_else(|| into_3(facts))
}

fn into_1(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P1)
}

fn into_2(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P2)
}

fn into_3(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P3)
}

fn rules_1_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.outcome(1) == Status::Succeeded && let Some(go) = into_2(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
    }
    if matches!(select.outcome(1), Status::Failed(_)) && let Some(go) = into_3(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
    }
    None
}

fn rules_2_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.outcome(1) == Status::Succeeded && let Some(go) = into_3(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
    }
    None
}

fn rules_3_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(0)) && let Some(go) = into_1(facts).and_then(|path| select.go(path, 1)) {
        return Some(go.by_event());
    }
    None
}

#[cfg(debug_assertions)]
fn reached(state: StateId) {
    match state.0 {
        0 => {
            let _ = core::hint::black_box(0_u16);
        }
        1 => {
            let _ = core::hint::black_box(1_u16);
        }
        2 => {
            let _ = core::hint::black_box(2_u16);
        }
        3 => {
            let _ = core::hint::black_box(3_u16);
        }
        _ => {}
    }
}
}

/// Every state tree of the game.
pub static TREES: &[&dyn states_core::TreeCode] = &[&tree_stall::Tree];

/// Every query of the game.
pub static QUERIES: &[&dyn states_core::query::QueryCode] = &[];

pub fn state_tags(declarations: &mut gas_core::tags::TagDeclarations) -> Option<()> {
    let _ = declarations;
    Some(())
}
