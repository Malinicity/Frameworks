// The content of the document, as written by the compiler. Do not edit.

pub mod tree_guard {
    use states_core::{Board, Compiled, EventId, Facts, Failed, Level, Move, Priority, Selection, StateId, Status, TreeCode};

const P1: &[StateId] = &[StateId(0), StateId(1)];
const P3: &[StateId] = &[StateId(0), StateId(2), StateId(3)];
const P4: &[StateId] = &[StateId(0), StateId(2), StateId(4)];
const P5: &[StateId] = &[StateId(0), StateId(5)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Guard"
    }

    fn hash(&self) -> u64 {
        16973818275035530611
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Alive", "Idle", "Combat", "Attack", "Recover", "Dead"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &["Can.Fight", "State.Combat"]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &["Die", "Engage"]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &["Swing"]
    }

    fn held(&self, state: StateId) -> &'static [u16] {
        match state.0 {
            2 => &[1],
            _ => &[],
        }
    }

    fn path(&self, leaf: StateId) -> Option<&'static [StateId]> {
        match leaf.0 {
            1 => Some(P1),
            3 => Some(P3),
            4 => Some(P4),
            5 => Some(P5),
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
            (1, Priority::Critical) => rules_0_critical(select, facts),
            (1, Priority::Normal) => rules_1_normal(select, facts),
            (3, Priority::Critical) => rules_0_critical(select, facts),
            (3, Priority::Normal) => rules_3_normal(select, facts),
            (4, Priority::Critical) => rules_0_critical(select, facts),
            (4, Priority::Normal) => rules_4_normal(select, facts),
            (5, Priority::Critical) => rules_0_critical(select, facts),
            _ => None,
        }
    }

    fn tasks(&self, state: StateId) -> usize {
        match state.0 {
            3 => 1,
            4 => 1,
            _ => 0,
        }
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        if state.0 == 3 {
                board.open(StateId(3), 0, 0);
            }
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        match state.0 {
            3 => {
                let said = board.status(StateId(3), 0);
                level.required(0, || said);
            },
            4 => {
                let over = level.elapsed() >= 0.5_f64;
                level.required(0, || if over { Status::Succeeded } else { Status::Running });
            },
            _ => {},
        }
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts).or_else(|| into_2(facts)).or_else(|| into_5(facts))
}

fn into_1(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P1)
}

fn into_2(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    if !facts.has(0) {
        return None;
    }
    into_3(facts).or_else(|| into_4(facts))
}

fn into_3(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P3)
}

fn into_4(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P4)
}

fn into_5(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P5)
}

fn rules_0_critical(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(0)) && let Some(go) = into_5(facts).and_then(|path| select.go(path, 1)) {
        return Some(go.by_event());
    }
    None
}

fn rules_1_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(1)) && let Some(go) = into_2(facts).and_then(|path| select.go(path, 1)) {
        return Some(go.by_event());
    }
    None
}

fn rules_3_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.outcome(2) == Status::Succeeded && let Some(go) = into_4(facts).and_then(|path| select.go(path, 2)) {
        return Some(go);
    }
    if matches!(select.outcome(2), Status::Failed(_)) && let Some(go) = into_1(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
    }
    None
}

fn rules_4_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.outcome(2) == Status::Succeeded && let Some(go) = into_3(facts).and_then(|path| select.go(path, 2)) {
        return Some(go);
    }
    if select.elapsed(2) >= 2_f64 && let Some(go) = into_1(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
    }
    None
}
}

pub mod tree_chest {
    use dialogue_core::Action;
    use states_core::{Board, Compiled, Duty, EventId, Facts, Failed, Level, Move, Priority, Selection, StateId, TreeCode};

const P1: &[StateId] = &[StateId(0), StateId(1)];
const P2: &[StateId] = &[StateId(0), StateId(2)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Chest"
    }

    fn hash(&self) -> u64 {
        6194881841802542982
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Chest", "Closed", "Opened"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &["State.Open"]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &["Open"]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn held(&self, state: StateId) -> &'static [u16] {
        match state.0 {
            2 => &[0],
            _ => &[],
        }
    }

    fn path(&self, leaf: StateId) -> Option<&'static [StateId]> {
        match leaf.0 {
            1 => Some(P1),
            2 => Some(P2),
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
            _ => None,
        }
    }

    fn tasks(&self, state: StateId) -> usize {
        match state.0 {
            2 => 2,
            _ => 0,
        }
    }

    fn duty(&self, state: StateId, task: u8) -> Option<Duty> {
        match (state.0, task) {
            (2, 0) => Some(Duty::Act(Action::TakeItem { key: 0, count: 1 })),
            (2, 1) => Some(Duty::Act(Action::StartQuest(0))),
            _ => None,
        }
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        if state.0 == 2 {
                board.open_duty(StateId(2), 0);
                board.open_duty(StateId(2), 1);
            }
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        if state.0 == 2 {
                let said = board.status(StateId(2), 0);
                level.required(0, || said);
                let said = board.status(StateId(2), 1);
                level.required(1, || said);
            }
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts).or_else(|| into_2(facts))
}

fn into_1(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P1)
}

fn into_2(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let held = facts.item_count(0) >= 1;
    if !held {
        return None;
    }
    Some(P2)
}

fn rules_1_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(0)) && let Some(go) = into_2(facts).and_then(|path| select.go(path, 1)) {
        return Some(go.by_event());
    }
    None
}
}

/// Every state tree of the game.
pub static TREES: &[&dyn states_core::TreeCode] = &[&tree_guard::Tree, &tree_chest::Tree];

pub fn state_tags(declarations: &mut gas_core::tags::TagDeclarations) -> Option<()> {
    match declarations.add("Can.Fight") {
        Ok(_) | Err(gas_core::tags::TagError::Duplicate) => {}
        Err(_) => return None,
    }
    match declarations.add("State.Combat") {
        Ok(_) | Err(gas_core::tags::TagError::Duplicate) => {}
        Err(_) => return None,
    }
    match declarations.add("State.Open") {
        Ok(_) | Err(gas_core::tags::TagError::Duplicate) => {}
        Err(_) => return None,
    }
    Some(())
}
