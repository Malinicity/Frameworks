// The content of the document, as written by the compiler. Do not edit.


pub fn tags(declarations: &mut gas_core::tags::TagDeclarations) -> Option<()> {
    declarations.add("State.Warded").ok()?;
    Some(())
}

pub fn declare(library: &mut gas_core::library::Library, table: &gas_core::tags::TagTable) -> Option<()> {
    let mut effect = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::Infinite);
    effect.components = vec![gas_core::effects::Component::TargetTags(vec![table.find("State.Warded")?])];
    library.effect("Ward", effect).ok()?;
    let mut effect = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::Duration);
    effect.duration = 3.0;
    library.effect("Burn", effect).ok()?;
    let mut effect = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::Infinite);
    effect.period = 1.0;
    library.effect("Pulse", effect).ok()?;
    let effect = gas_core::effects::EffectDefinition::new(gas_core::effects::DurationPolicy::Infinite);
    library.effect("Drain", effect).ok()?;
    Some(())
}

pub mod tree_guard {
    use states_core::{Board, Compiled, EventId, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, Status, TreeCode};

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
        1171199804063284381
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

    fn conditions_read(&self) -> Reads {
        Reads {
            items: false,
            quests: false,
        }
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
        #[cfg(debug_assertions)]
        reached(state);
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

fn above_3(facts: &Facts<'_>) -> Option<()> {
    if !facts.has(0) {
        return None;
    }
    Some(())
}

fn above_4(facts: &Facts<'_>) -> Option<()> {
    if !facts.has(0) {
        return None;
    }
    Some(())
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
    if select.outcome(2) == Status::Succeeded && above_4(facts).is_some() && let Some(go) = into_4(facts).and_then(|path| select.go(path, 2)) {
        return Some(go);
    }
    if matches!(select.outcome(2), Status::Failed(_)) && let Some(go) = into_1(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
    }
    None
}

fn rules_4_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.outcome(2) == Status::Succeeded && above_3(facts).is_some() && let Some(go) = into_3(facts).and_then(|path| select.go(path, 2)) {
        return Some(go);
    }
    if select.elapsed(2) >= 2_f64 && let Some(go) = into_1(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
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
        4 => {
            let _ = core::hint::black_box(4_u16);
        }
        5 => {
            let _ = core::hint::black_box(5_u16);
        }
        _ => {}
    }
}
}

pub mod tree_chest {
    use dialogue_core::Action;
    use states_core::{Board, Compiled, Duty, EventId, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, TreeCode};

const P1: &[StateId] = &[StateId(0), StateId(1)];
const P2: &[StateId] = &[StateId(0), StateId(2)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Chest"
    }

    fn hash(&self) -> u64 {
        9265418811892315967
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

    fn conditions_read(&self) -> Reads {
        Reads {
            items: true,
            quests: false,
        }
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
        #[cfg(debug_assertions)]
        reached(state);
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
        _ => {}
    }
}
}

pub mod tree_scout {
    use states_core::{Board, Compiled, Duty, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, TreeCode};

const P0: &[StateId] = &[StateId(0)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Scout"
    }

    fn hash(&self) -> u64 {
        14131110138537682557
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Scout"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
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
            0 => Some(P0),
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
        let _ = (priority, select, facts);
        None
    }

    fn tasks(&self, state: StateId) -> usize {
        match state.0 {
            0 => 1,
            _ => 0,
        }
    }

    fn duty(&self, state: StateId, task: u8) -> Option<Duty> {
        match (state.0, task) {
            (0, 0) => Some(Duty::Query("Flank", None)),
            _ => None,
        }
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state);
        if state.0 == 0 {
                board.open_duty(StateId(0), 0);
            }
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        if state.0 == 0 {
                let said = board.status(StateId(0), 0);
                level.required(0, || said);
            }
    }
}

fn into_0(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P0)
}

#[cfg(debug_assertions)]
fn reached(state: StateId) {
    if state.0 == 0 {
            let _ = core::hint::black_box(0_u16);
        }
}
}

pub mod tree_stalk {
    use states_core::{Board, Compiled, Duty, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, TreeCode};

const P0: &[StateId] = &[StateId(0)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Stalk"
    }

    fn hash(&self) -> u64 {
        9294348605100455327
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Stalk"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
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
            0 => Some(P0),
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
        let _ = (priority, select, facts);
        None
    }

    fn tasks(&self, state: StateId) -> usize {
        match state.0 {
            0 => 1,
            _ => 0,
        }
    }

    fn duty(&self, state: StateId, task: u8) -> Option<Duty> {
        match (state.0, task) {
            (0, 0) => Some(Duty::Query("Surround", None)),
            _ => None,
        }
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state);
        if state.0 == 0 {
                board.open_duty(StateId(0), 0);
            }
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        if state.0 == 0 {
                let said = board.status(StateId(0), 0);
                level.required(0, || said);
            }
    }
}

fn into_0(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P0)
}

#[cfg(debug_assertions)]
fn reached(state: StateId) {
    if state.0 == 0 {
            let _ = core::hint::black_box(0_u16);
        }
}
}

pub mod tree_timer {
    use states_core::{Board, Compiled, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, Status, TreeCode};

const P1: &[StateId] = &[StateId(0), StateId(1)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Timer"
    }

    fn hash(&self) -> u64 {
        11312410660278995194
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Timer", "Waiting"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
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
        let _ = (priority, select, facts);
        None
    }

    fn tasks(&self, state: StateId) -> usize {
        match state.0 {
            1 => 1,
            _ => 0,
        }
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state);
        let _ = (state, board);
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        let _ = board;
        if state.0 == 1 {
                let over = level.elapsed() >= 1_f64;
                level.required(0, || if over { Status::Succeeded } else { Status::Running });
            }
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts)
}

fn into_1(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P1)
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
        _ => {}
    }
}
}

pub mod tree_bare {
    use states_core::{Board, Compiled, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, TreeCode};

const P0: &[StateId] = &[StateId(0)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Bare"
    }

    fn hash(&self) -> u64 {
        9774684035779073704
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Bare"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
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
            0 => Some(P0),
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
        let _ = (priority, select, facts);
        None
    }

    fn tasks(&self, state: StateId) -> usize {
        let _ = state;
        0
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state);
        let _ = (state, board);
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        let _ = (state, level, board);
    }
}

fn into_0(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P0)
}

#[cfg(debug_assertions)]
fn reached(state: StateId) {
    if state.0 == 0 {
            let _ = core::hint::black_box(0_u16);
        }
}
}

pub mod tree_every {
    use dialogue_core::Action;
    use states_core::{Board, Compiled, Duty, EventId, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, Status, TreeCode};

const P1: &[StateId] = &[StateId(0), StateId(1)];
const P2: &[StateId] = &[StateId(0), StateId(2)];
const P3: &[StateId] = &[StateId(0), StateId(3)];
const P4: &[StateId] = &[StateId(0), StateId(4)];
const P5: &[StateId] = &[StateId(0), StateId(5)];
const P6: &[StateId] = &[StateId(0), StateId(6)];
const P7: &[StateId] = &[StateId(0), StateId(7)];
const P8: &[StateId] = &[StateId(0), StateId(8)];
const P9: &[StateId] = &[StateId(0), StateId(9)];
const P10: &[StateId] = &[StateId(0), StateId(10)];
const P11: &[StateId] = &[StateId(0), StateId(11)];
const P12: &[StateId] = &[StateId(0), StateId(12)];
const P13: &[StateId] = &[StateId(0), StateId(13)];
const P14: &[StateId] = &[StateId(0), StateId(14)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Every"
    }

    fn hash(&self) -> u64 {
        779295275451614289
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Every", "Send", "Tag", "Untag", "Give", "Take", "Start", "Happen", "Cue", "Activate", "Trade", "Owns", "Stands", "Measures", "Needs"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &["State.Ready", "State.Busy"]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &["Stop"]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &["Do.Something"]
    }

    fn conditions_read(&self) -> Reads {
        Reads {
            items: true,
            quests: true,
        }
    }

    fn held(&self, state: StateId) -> &'static [u16] {
        match state.0 {
            14 => &[1],
            _ => &[],
        }
    }

    fn path(&self, leaf: StateId) -> Option<&'static [StateId]> {
        match leaf.0 {
            1 => Some(P1),
            2 => Some(P2),
            3 => Some(P3),
            4 => Some(P4),
            5 => Some(P5),
            6 => Some(P6),
            7 => Some(P7),
            8 => Some(P8),
            9 => Some(P9),
            10 => Some(P10),
            11 => Some(P11),
            12 => Some(P12),
            13 => Some(P13),
            14 => Some(P14),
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
            (1, Priority::High) => rules_0_high(select, facts),
            (1, Priority::Normal) => rules_0_normal(select, facts),
            (2, Priority::Critical) => rules_0_critical(select, facts),
            (2, Priority::High) => rules_0_high(select, facts),
            (2, Priority::Normal) => rules_0_normal(select, facts),
            (3, Priority::Critical) => rules_0_critical(select, facts),
            (3, Priority::High) => rules_0_high(select, facts),
            (3, Priority::Normal) => rules_0_normal(select, facts),
            (4, Priority::Critical) => rules_0_critical(select, facts),
            (4, Priority::High) => rules_0_high(select, facts),
            (4, Priority::Normal) => rules_0_normal(select, facts),
            (5, Priority::Critical) => rules_0_critical(select, facts),
            (5, Priority::High) => rules_0_high(select, facts),
            (5, Priority::Normal) => rules_0_normal(select, facts),
            (6, Priority::Critical) => rules_0_critical(select, facts),
            (6, Priority::High) => rules_0_high(select, facts),
            (6, Priority::Normal) => rules_0_normal(select, facts),
            (7, Priority::Critical) => rules_0_critical(select, facts),
            (7, Priority::High) => rules_0_high(select, facts),
            (7, Priority::Normal) => rules_0_normal(select, facts),
            (8, Priority::Critical) => rules_0_critical(select, facts),
            (8, Priority::High) => rules_0_high(select, facts),
            (8, Priority::Normal) => rules_0_normal(select, facts),
            (9, Priority::Critical) => rules_0_critical(select, facts),
            (9, Priority::High) => rules_0_high(select, facts),
            (9, Priority::Normal) => rules_0_normal(select, facts),
            (10, Priority::Critical) => rules_0_critical(select, facts),
            (10, Priority::High) => rules_0_high(select, facts),
            (10, Priority::Normal) => rules_0_normal(select, facts),
            (11, Priority::Critical) => rules_0_critical(select, facts),
            (11, Priority::High) => rules_0_high(select, facts),
            (11, Priority::Normal) => rules_0_normal(select, facts),
            (12, Priority::Critical) => rules_0_critical(select, facts),
            (12, Priority::High) => rules_0_high(select, facts),
            (12, Priority::Normal) => rules_0_normal(select, facts),
            (13, Priority::Critical) => rules_0_critical(select, facts),
            (13, Priority::High) => rules_0_high(select, facts),
            (13, Priority::Normal) => rules_0_normal(select, facts),
            (14, Priority::Critical) => rules_0_critical(select, facts),
            (14, Priority::High) => rules_0_high(select, facts),
            (14, Priority::Normal) => rules_0_normal(select, facts),
            _ => None,
        }
    }

    fn tasks(&self, state: StateId) -> usize {
        match state.0 {
            1 => 1,
            2 => 1,
            3 => 1,
            4 => 1,
            5 => 1,
            6 => 1,
            7 => 1,
            8 => 1,
            9 => 1,
            10 => 1,
            14 => 2,
            _ => 0,
        }
    }

    fn duty(&self, state: StateId, task: u8) -> Option<Duty> {
        match (state.0, task) {
            (1, 0) => Some(Duty::Act(Action::SendEvent(7))),
            (2, 0) => Some(Duty::Act(Action::AddTag(3))),
            (3, 0) => Some(Duty::Act(Action::RemoveTag(3))),
            (4, 0) => Some(Duty::Act(Action::GiveItem { key: 0, count: 1 })),
            (5, 0) => Some(Duty::Act(Action::TakeItem { key: 0, count: 1 })),
            (6, 0) => Some(Duty::Act(Action::StartQuest(0))),
            (7, 0) => Some(Duty::Act(Action::QuestEvent(5))),
            (8, 0) => Some(Duty::Act(Action::PlayCue(1))),
            (9, 0) => Some(Duty::Act(Action::ActivateAbility(0))),
            (10, 0) => Some(Duty::Act(Action::Trade { key: 0, count: 1, give: 1, units: 2 })),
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
            },
            3 => {
                board.open_duty(StateId(3), 0);
            },
            4 => {
                board.open_duty(StateId(4), 0);
            },
            5 => {
                board.open_duty(StateId(5), 0);
            },
            6 => {
                board.open_duty(StateId(6), 0);
            },
            7 => {
                board.open_duty(StateId(7), 0);
            },
            8 => {
                board.open_duty(StateId(8), 0);
            },
            9 => {
                board.open_duty(StateId(9), 0);
            },
            10 => {
                board.open_duty(StateId(10), 0);
            },
            14 => {
                board.open(StateId(14), 0, 0);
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
            },
            3 => {
                let said = board.status(StateId(3), 0);
                level.required(0, || said);
            },
            4 => {
                let said = board.status(StateId(4), 0);
                level.required(0, || said);
            },
            5 => {
                let said = board.status(StateId(5), 0);
                level.required(0, || said);
            },
            6 => {
                let said = board.status(StateId(6), 0);
                level.required(0, || said);
            },
            7 => {
                let said = board.status(StateId(7), 0);
                level.required(0, || said);
            },
            8 => {
                let said = board.status(StateId(8), 0);
                level.required(0, || said);
            },
            9 => {
                let said = board.status(StateId(9), 0);
                level.required(0, || said);
            },
            10 => {
                let said = board.status(StateId(10), 0);
                level.required(0, || said);
            },
            14 => {
                let said = board.status(StateId(14), 0);
                level.required(0, || said);
                let over = level.elapsed() >= 1_f64;
                level.required(1, || if over { Status::Succeeded } else { Status::Running });
            },
            _ => {},
        }
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts).or_else(|| into_2(facts)).or_else(|| into_3(facts)).or_else(|| into_4(facts)).or_else(|| into_5(facts)).or_else(|| into_6(facts)).or_else(|| into_7(facts)).or_else(|| into_8(facts)).or_else(|| into_9(facts)).or_else(|| into_10(facts)).or_else(|| into_11(facts)).or_else(|| into_12(facts)).or_else(|| into_13(facts)).or_else(|| into_14(facts))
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

fn into_4(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P4)
}

fn into_5(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P5)
}

fn into_6(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P6)
}

fn into_7(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P7)
}

fn into_8(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P8)
}

fn into_9(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P9)
}

fn into_10(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P10)
}

fn into_11(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let held = facts.item_count(0) >= 2;
    if !held {
        return None;
    }
    Some(P11)
}

fn into_12(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let held = facts.quest_state(0) == 1;
    if !held {
        return None;
    }
    Some(P12)
}

fn into_13(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let held = facts.attribute(0) >= 10.0;
    if !held {
        return None;
    }
    Some(P13)
}

fn into_14(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    if !facts.has(0) {
        return None;
    }
    Some(P14)
}

fn rules_0_critical(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(0)) && let Some(go) = into_3(facts).and_then(|path| select.go(path, 1)) {
        return Some(go.by_event());
    }
    if matches!(select.outcome(0), Status::Failed(_)) && let Some(go) = into_5(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
    }
    None
}

fn rules_0_high(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.elapsed(0) >= 3_f64 && let Some(go) = into_2(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
    }
    if select.outcome(0) == Status::Succeeded && let Some(go) = into_4(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
    }
    None
}

fn rules_0_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if let Some(go) = into_1(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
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
        4 => {
            let _ = core::hint::black_box(4_u16);
        }
        5 => {
            let _ = core::hint::black_box(5_u16);
        }
        6 => {
            let _ = core::hint::black_box(6_u16);
        }
        7 => {
            let _ = core::hint::black_box(7_u16);
        }
        8 => {
            let _ = core::hint::black_box(8_u16);
        }
        9 => {
            let _ = core::hint::black_box(9_u16);
        }
        10 => {
            let _ = core::hint::black_box(10_u16);
        }
        11 => {
            let _ = core::hint::black_box(11_u16);
        }
        12 => {
            let _ = core::hint::black_box(12_u16);
        }
        13 => {
            let _ = core::hint::black_box(13_u16);
        }
        14 => {
            let _ = core::hint::black_box(14_u16);
        }
        _ => {}
    }
}
}

pub mod tree_watch {
    use dialogue_core::Action;
    use states_core::{Board, Compiled, Duty, EventId, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, TreeCode};

const P1: &[StateId] = &[StateId(0), StateId(1)];
const P2: &[StateId] = &[StateId(0), StateId(2)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Watch"
    }

    fn hash(&self) -> u64 {
        10862202425710605794
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Watch", "Fine", "Hurt"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &["Check"]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn conditions_read(&self) -> Reads {
        Reads {
            items: true,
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
            (1, Priority::Normal) => rules_0_normal(select, facts),
            (2, Priority::Normal) => rules_0_normal(select, facts),
            _ => None,
        }
    }

    fn tasks(&self, state: StateId) -> usize {
        match state.0 {
            1 => 1,
            _ => 0,
        }
    }

    fn duty(&self, state: StateId, task: u8) -> Option<Duty> {
        match (state.0, task) {
            (1, 0) => Some(Duty::Act(Action::StartQuest(0))),
            _ => None,
        }
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state);
        if state.0 == 1 {
                board.open_duty(StateId(1), 0);
            }
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        if state.0 == 1 {
                let said = board.status(StateId(1), 0);
                level.required(0, || said);
            }
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts).or_else(|| into_2(facts))
}

fn into_1(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let held = facts.item_count(0) >= 1;
    if !held {
        return None;
    }
    Some(P1)
}

fn into_2(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P2)
}

fn rules_0_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(0)) && let Some(go) = into_1(facts).and_then(|path| select.again(path, 1)) {
        return Some(go.by_event());
    }
    if select.event() == Some(EventId(0)) && let Some(go) = into_2(facts).and_then(|path| select.go(path, 1)) {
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
        _ => {}
    }
}
}

pub mod tree_door {
    use states_core::{Board, Compiled, EventId, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, TreeCode};

const P1: &[StateId] = &[StateId(0), StateId(1)];
const P2: &[StateId] = &[StateId(0), StateId(2)];
const P3: &[StateId] = &[StateId(0), StateId(3)];
const P4: &[StateId] = &[StateId(0), StateId(4)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Door"
    }

    fn hash(&self) -> u64 {
        18269420611170859810
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Door", "Shut", "Sorting", "Open", "Refused"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &["Has.Key"]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &["Knock"]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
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
            4 => Some(P4),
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

    fn immediate(
        &self,
        select: &mut Selection<'_, Compiled>,
        facts: &Facts<'_>,
    ) -> Option<Move<StateId>> {
        match select.leaf()?.0 {
            2 => at_once_2_normal(select, facts),
            _ => None,
        }
    }

    fn tasks(&self, state: StateId) -> usize {
        let _ = state;
        0
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state);
        let _ = (state, board);
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        let _ = (state, level, board);
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts).or_else(|| into_2(facts)).or_else(|| into_3(facts)).or_else(|| into_4(facts))
}

fn into_1(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P1)
}

fn into_2(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P2)
}

fn into_3(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    if !facts.has(0) {
        return None;
    }
    Some(P3)
}

fn into_4(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P4)
}

fn rules_1_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(0)) && let Some(go) = into_2(facts).and_then(|path| select.go(path, 1)) {
        return Some(go.by_event());
    }
    None
}

fn at_once_2_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if let Some(go) = into_3(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
    }
    if let Some(go) = into_4(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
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
        4 => {
            let _ = core::hint::black_box(4_u16);
        }
        _ => {}
    }
}
}

pub mod tree_counter {
    use states_core::{Board, Compiled, Duty, EventId, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, Status, TreeCode, Value};

const P1: &[StateId] = &[StateId(0), StateId(1)];
const P2: &[StateId] = &[StateId(0), StateId(2)];
const P3: &[StateId] = &[StateId(0), StateId(3)];
const P4: &[StateId] = &[StateId(0), StateId(4)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Counter"
    }

    fn hash(&self) -> u64 {
        4260620614905852996
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Counter", "Idle", "Count", "Full", "Seek"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &["Hit", "Look"]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn variables(&self) -> &'static [(&'static str, Value)] {
        &[("hits", Value::Whole(0_i64)), ("spot", Value::Place([0.0_f64; 3])), ("ready", Value::Flag(false)), ("ratio", Value::Number(0.5_f64))]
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
            4 => Some(P4),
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
            (4, Priority::Normal) => rules_4_normal(select, facts),
            _ => None,
        }
    }

    fn tasks(&self, state: StateId) -> usize {
        match state.0 {
            2 => 3,
            4 => 1,
            _ => 0,
        }
    }

    fn duty(&self, state: StateId, task: u8) -> Option<Duty> {
        match (state.0, task) {
            (4, 0) => Some(Duty::Query("Flank", Some(1))),
            _ => None,
        }
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state, board);
        if state.0 == 4 {
                board.open_duty(StateId(4), 0);
            }
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        match state.0 {
            2 => {
                level.required(0, || {
                    board.add(0, Value::Whole(0_i64), 1_f64);
                    Status::Succeeded
                });
                level.required(1, || {
                    board.put(2, Value::Flag(true));
                    Status::Succeeded
                });
                level.required(2, || {
                    board.add(3, Value::Number(0.5_f64), 0.25_f64);
                    Status::Succeeded
                });
            },
            4 => {
                let said = board.status(StateId(4), 0);
                level.required(0, || said);
            },
            _ => {},
        }
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts).or_else(|| into_2(facts)).or_else(|| into_3(facts)).or_else(|| into_4(facts))
}

fn into_1(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P1)
}

fn into_2(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P2)
}

fn into_3(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let value = facts.value(0);
    if value.is_nan() || value < 2_f64 {
        return None;
    }
    Some(P3)
}

fn into_4(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P4)
}

fn rules_1_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if let Some(go) = into_3(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
    }
    if select.event() == Some(EventId(0)) && let Some(go) = into_2(facts).and_then(|path| select.go(path, 1)) {
        return Some(go.by_event());
    }
    if select.event() == Some(EventId(1)) && let Some(go) = into_4(facts).and_then(|path| select.go(path, 1)) {
        return Some(go.by_event());
    }
    None
}

fn rules_2_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.outcome(1) == Status::Succeeded && let Some(go) = into_1(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
    }
    None
}

fn rules_4_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.outcome(1) == Status::Succeeded && let Some(go) = into_1(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
    }
    None
}

#[cfg(debug_assertions)]
fn reached(state: StateId, board: &Board) {
    let _held_0 = match board.value(0) {
        Some(states_core::Value::Whole(held)) => held,
        _ => 0_i64,
    };
    let _held_2 = match board.value(2) {
        Some(states_core::Value::Flag(held)) => held,
        _ => false,
    };
    let _held_3 = match board.value(3) {
        Some(states_core::Value::Number(held)) => held,
        _ => 0.5_f64,
    };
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
        4 => {
            let _ = core::hint::black_box(4_u16);
        }
        _ => {}
    }
}
}

pub mod tree_chooser {
    use states_core::{Board, Compiled, EventId, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, TreeCode, Value};

const P1: &[StateId] = &[StateId(0), StateId(1)];
const P3: &[StateId] = &[StateId(0), StateId(2), StateId(3)];
const P4: &[StateId] = &[StateId(0), StateId(2), StateId(4)];
const P6: &[StateId] = &[StateId(0), StateId(5), StateId(6)];
const P7: &[StateId] = &[StateId(0), StateId(5), StateId(7)];
const P8: &[StateId] = &[StateId(0), StateId(5), StateId(8)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Chooser"
    }

    fn hash(&self) -> u64 {
        9414081276437733796
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Chooser", "Idle", "Best", "Calm", "Angry", "Draw", "Often", "Never", "Rare"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &["Best", "Draw", "Back"]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn variables(&self) -> &'static [(&'static str, Value)] {
        &[("calm", Value::Number(1_f64)), ("anger", Value::Number(0_f64))]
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
            3 => Some(P3),
            4 => Some(P4),
            6 => Some(P6),
            7 => Some(P7),
            8 => Some(P8),
            _ => None,
        }
    }

    fn start(
        &self,
        select: &mut Selection<'_, Compiled>,
        facts: &Facts<'_>,
    ) -> Option<Move<StateId>> {
        into_0(select, facts).and_then(|path| select.go(path, 0))
    }

    fn transition(
        &self,
        priority: Priority,
        select: &mut Selection<'_, Compiled>,
        facts: &Facts<'_>,
    ) -> Option<Move<StateId>> {
        match (select.leaf()?.0, priority) {
            (1, Priority::Normal) => rules_1_normal(select, facts),
            (3, Priority::Normal) => rules_2_normal(select, facts),
            (4, Priority::Normal) => rules_2_normal(select, facts),
            (6, Priority::Normal) => rules_5_normal(select, facts),
            (7, Priority::Normal) => rules_5_normal(select, facts),
            (8, Priority::Normal) => rules_5_normal(select, facts),
            _ => None,
        }
    }

    fn tasks(&self, state: StateId) -> usize {
        let _ = state;
        0
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state, board);
        let _ = (state, board);
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        let _ = (state, level, board);
    }
}

fn into_0(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(select, facts).or_else(|| into_2(select, facts)).or_else(|| into_5(select, facts))
}

fn into_1(_: &mut Selection<'_, Compiled>, _: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P1)
}

fn into_2(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let paths = [into_3(select, facts), into_4(select, facts)];
    states_core::best(&paths, &[facts.value(0), facts.value(1)])
}

fn into_3(_: &mut Selection<'_, Compiled>, _: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P3)
}

fn into_4(_: &mut Selection<'_, Compiled>, _: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P4)
}

fn into_5(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let paths = [into_6(select, facts), into_7(select, facts), into_8(select, facts)];
    select.weighted(&paths, &[3, 0, 1])
}

fn into_6(_: &mut Selection<'_, Compiled>, _: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P6)
}

fn into_7(_: &mut Selection<'_, Compiled>, _: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P7)
}

fn into_8(_: &mut Selection<'_, Compiled>, _: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P8)
}

fn rules_1_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(0)) && let Some(go) = into_2(select, facts).and_then(|path| select.go(path, 1)) {
        return Some(go.by_event());
    }
    if select.event() == Some(EventId(1)) && let Some(go) = into_5(select, facts).and_then(|path| select.go(path, 1)) {
        return Some(go.by_event());
    }
    None
}

fn rules_2_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(2)) && let Some(go) = into_1(select, facts).and_then(|path| select.go(path, 1)) {
        return Some(go.by_event());
    }
    None
}

fn rules_5_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(2)) && let Some(go) = into_1(select, facts).and_then(|path| select.go(path, 1)) {
        return Some(go.by_event());
    }
    None
}

#[cfg(debug_assertions)]
fn reached(state: StateId, board: &Board) {
    let _held_0 = match board.value(0) {
        Some(states_core::Value::Number(held)) => held,
        _ => 1_f64,
    };
    let _held_1 = match board.value(1) {
        Some(states_core::Value::Number(held)) => held,
        _ => 0_f64,
    };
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
        4 => {
            let _ = core::hint::black_box(4_u16);
        }
        5 => {
            let _ = core::hint::black_box(5_u16);
        }
        6 => {
            let _ = core::hint::black_box(6_u16);
        }
        7 => {
            let _ = core::hint::black_box(7_u16);
        }
        8 => {
            let _ = core::hint::black_box(8_u16);
        }
        _ => {}
    }
}
}

pub mod tree_step {
    use states_core::{Board, Compiled, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, Status, TreeCode, Value};

const P1: &[StateId] = &[StateId(0), StateId(1)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Step"
    }

    fn hash(&self) -> u64 {
        3692255041749235635
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Step", "Add"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn variables(&self) -> &'static [(&'static str, Value)] {
        &[("total", Value::Whole(0_i64)), ("own", Value::Whole(5_i64))]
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
        let _ = (priority, select, facts);
        None
    }

    fn tasks(&self, state: StateId) -> usize {
        match state.0 {
            1 => 2,
            _ => 0,
        }
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state, board);
        let _ = (state, board);
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        if state.0 == 1 {
                level.required(0, || {
                    board.add(0, Value::Whole(0_i64), 1_f64);
                    Status::Succeeded
                });
                level.required(1, || {
                    board.add(1, Value::Whole(5_i64), 1_f64);
                    Status::Succeeded
                });
            }
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts)
}

fn into_1(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P1)
}

#[cfg(debug_assertions)]
fn reached(state: StateId, board: &Board) {
    let _held_0 = match board.value(0) {
        Some(states_core::Value::Whole(held)) => held,
        _ => 0_i64,
    };
    let _held_1 = match board.value(1) {
        Some(states_core::Value::Whole(held)) => held,
        _ => 5_i64,
    };
    match state.0 {
        0 => {
            let _ = core::hint::black_box(0_u16);
        }
        1 => {
            let _ = core::hint::black_box(1_u16);
        }
        _ => {}
    }
}
}

pub mod tree_caller {
    use states_core::{Board, Compiled, EventId, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, Status, TreeCode, Value};

const P1: &[StateId] = &[StateId(0), StateId(1)];
const P4: &[StateId] = &[StateId(0), StateId(2), StateId(3), StateId(4)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Caller"
    }

    fn hash(&self) -> u64 {
        13393859660941131119
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Caller", "Idle", "Work", "Work/Step", "Work/Add"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &["Go"]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn variables(&self) -> &'static [(&'static str, Value)] {
        &[("steps", Value::Whole(0_i64)), ("Work/own", Value::Whole(5_i64))]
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
            4 => Some(P4),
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
            (4, Priority::Normal) => rules_2_normal(select, facts),
            _ => None,
        }
    }

    fn tasks(&self, state: StateId) -> usize {
        match state.0 {
            4 => 2,
            _ => 0,
        }
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state, board);
        if state.0 == 3 {
                board.put(1, Value::Whole(5_i64));
            }
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        if state.0 == 4 {
                level.required(0, || {
                    board.add(0, Value::Whole(0_i64), 1_f64);
                    Status::Succeeded
                });
                level.required(1, || {
                    board.add(1, Value::Whole(5_i64), 1_f64);
                    Status::Succeeded
                });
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
    into_3(facts)
}

fn into_3(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_4(facts)
}

fn into_4(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P4)
}

fn rules_1_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(0)) && let Some(go) = into_2(facts).and_then(|path| select.go(path, 1)) {
        return Some(go.by_event());
    }
    None
}

fn rules_2_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.outcome(1) == Status::Succeeded && let Some(go) = into_1(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
    }
    None
}

#[cfg(debug_assertions)]
fn reached(state: StateId, board: &Board) {
    let _held_0 = match board.value(0) {
        Some(states_core::Value::Whole(held)) => held,
        _ => 0_i64,
    };
    let _held_1 = match board.value(1) {
        Some(states_core::Value::Whole(held)) if state.0 != 3 => held,
        _ => 5_i64,
    };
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
        4 => {
            let _ = core::hint::black_box(4_u16);
        }
        _ => {}
    }
}
}

pub mod tree_hunt {
    use states_core::{Board, Compiled, Duty, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, TreeCode, Value};

const P1: &[StateId] = &[StateId(0), StateId(1)];
const P2: &[StateId] = &[StateId(0), StateId(2)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Hunt"
    }

    fn hash(&self) -> u64 {
        12229630651605850478
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Hunt", "Strike", "Search"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn variables(&self) -> &'static [(&'static str, Value)] {
        &[("prey", Value::Actor(None))]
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
            (2, Priority::Normal) => rules_2_normal(select, facts),
            _ => None,
        }
    }

    fn tasks(&self, state: StateId) -> usize {
        match state.0 {
            1 => 1,
            _ => 0,
        }
    }

    fn duty(&self, state: StateId, task: u8) -> Option<Duty> {
        match (state.0, task) {
            (1, 0) => Some(Duty::Aim { ability: 0, event: 0, target: 0 }),
            _ => None,
        }
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state);
        if state.0 == 1 {
                board.open_duty(StateId(1), 0);
            }
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        if state.0 == 1 {
                let said = board.status(StateId(1), 0);
                level.required(0, || said);
            }
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts).or_else(|| into_2(facts))
}

fn into_1(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let value = facts.value(0);
    if value.is_nan() || value < 1_f64 {
        return None;
    }
    Some(P1)
}

fn into_2(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P2)
}

fn rules_2_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if let Some(go) = into_1(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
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
        _ => {}
    }
}
}

pub mod tree_nerves {
    use states_core::{Board, Compiled, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, TreeCode};

const P1: &[StateId] = &[StateId(0), StateId(1)];
const P2: &[StateId] = &[StateId(0), StateId(2)];
const P3: &[StateId] = &[StateId(0), StateId(3)];
const P4: &[StateId] = &[StateId(0), StateId(4)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Nerves"
    }

    fn hash(&self) -> u64 {
        3105049925124065373
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Nerves", "Alert", "Calm", "Uneasy", "Lost"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &["Is.Armed", "Is.Scared", "Is.Hurt"]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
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
            4 => Some(P4),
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
        let _ = (priority, select, facts);
        None
    }

    fn tasks(&self, state: StateId) -> usize {
        let _ = state;
        0
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state);
        let _ = (state, board);
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        let _ = (state, level, board);
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts).or_else(|| into_2(facts)).or_else(|| into_3(facts)).or_else(|| into_4(facts))
}

fn into_1(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    if !(facts.has(0) && facts.has(1)) {
        return None;
    }
    Some(P1)
}

fn into_2(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    if facts.has(2) || facts.has(1) {
        return None;
    }
    Some(P2)
}

fn into_3(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    if !(facts.has(2) || facts.has(1)) {
        return None;
    }
    Some(P3)
}

fn into_4(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P4)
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
        4 => {
            let _ = core::hint::black_box(4_u16);
        }
        _ => {}
    }
}
}

pub mod tree_triage {
    use states_core::{Board, Compiled, Derived, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, TreeCode, Value};

const P1: &[StateId] = &[StateId(0), StateId(1)];
const P2: &[StateId] = &[StateId(0), StateId(2)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Triage"
    }

    fn hash(&self) -> u64 {
        4164023349563344109
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Triage", "Fight", "Flee"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn variables(&self) -> &'static [(&'static str, Value)] {
        &[("health", Value::Number(0.0_f64)), ("rage", Value::Number(0.0_f64)), ("keys", Value::Number(0.0_f64))]
    }

    fn derived(&self) -> &'static [(u16, Derived)] {
        &[(0, Derived::Ratio(0, 1)), (1, Derived::Attribute(2)), (2, Derived::Items(0))]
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
        let _ = (priority, select, facts);
        None
    }

    fn tasks(&self, state: StateId) -> usize {
        let _ = state;
        0
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state);
        let _ = (state, board);
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        let _ = (state, level, board);
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts).or_else(|| into_2(facts))
}

fn into_1(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let value = facts.value(0);
    if value.is_nan() || value < 0.5_f64 {
        return None;
    }
    Some(P1)
}

fn into_2(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P2)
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
        _ => {}
    }
}
}

pub mod tree_volley {
    use states_core::{Board, Compiled, EventId, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, Status, TreeCode, Value};

const P1: &[StateId] = &[StateId(0), StateId(1)];
const P2: &[StateId] = &[StateId(0), StateId(2)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Volley"
    }

    fn hash(&self) -> u64 {
        2477171513967675778
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Volley", "Fire", "Rest"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &["Restart", "Again"]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn variables(&self) -> &'static [(&'static str, Value)] {
        &[("loaded", Value::Whole(1_i64)), ("eager", Value::Whole(2_i64)), ("calm", Value::Whole(1_i64))]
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
            (1, Priority::Normal) => rules_1_normal(select, facts).or_else(|| rules_0_normal(select, facts)),
            (2, Priority::Normal) => rules_0_normal(select, facts),
            _ => None,
        }
    }

    fn tasks(&self, state: StateId) -> usize {
        match state.0 {
            1 => 3,
            _ => 0,
        }
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state, board);
        let _ = (state, board);
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        if state.0 == 1 {
                level.required(0, || {
                    board.add(0, Value::Whole(1_i64), -1_f64);
                    Status::Succeeded
                });
                level.required(1, || {
                    board.add(1, Value::Whole(2_i64), -2_f64);
                    Status::Succeeded
                });
                let over = level.elapsed() >= 10_f64;
                level.required(2, || if over { Status::Succeeded } else { Status::Running });
            }
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let paths = [into_1(facts), into_2(facts)];
    states_core::best(&paths, &[facts.value(1), facts.value(2)])
}

fn into_1(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let value = facts.value(0);
    if value.is_nan() || value < 1_f64 {
        return None;
    }
    Some(P1)
}

fn into_2(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P2)
}

fn rules_0_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(0)) && let Some(go) = into_0(facts).and_then(|path| select.again(path, 0)) {
        return Some(go.by_event());
    }
    None
}

fn rules_1_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(1)) && let Some(go) = into_1(facts).and_then(|path| select.again(path, 1)) {
        return Some(go.by_event());
    }
    None
}

#[cfg(debug_assertions)]
fn reached(state: StateId, board: &Board) {
    let _held_0 = match board.value(0) {
        Some(states_core::Value::Whole(held)) => held,
        _ => 1_i64,
    };
    let _held_1 = match board.value(1) {
        Some(states_core::Value::Whole(held)) => held,
        _ => 2_i64,
    };
    let _held_2 = match board.value(2) {
        Some(states_core::Value::Whole(held)) => held,
        _ => 1_i64,
    };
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
        _ => {}
    }
}
}

pub mod tree_shooter {
    use states_core::{Board, Compiled, EventId, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, Status, TreeCode, Value};

const P3: &[StateId] = &[StateId(0), StateId(1), StateId(2), StateId(3)];
const P4: &[StateId] = &[StateId(0), StateId(1), StateId(2), StateId(4)];
const P5: &[StateId] = &[StateId(0), StateId(5)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Shooter"
    }

    fn hash(&self) -> u64 {
        14680809255096296046
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Shooter", "Work", "Work/Volley", "Work/Fire", "Work/Rest", "Idle"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &["Restart", "Again"]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn variables(&self) -> &'static [(&'static str, Value)] {
        &[("ammo", Value::Whole(1_i64)), ("Work/eager", Value::Whole(2_i64)), ("Work/calm", Value::Whole(1_i64))]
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
            (3, Priority::Normal) => rules_3_normal(select, facts).or_else(|| rules_2_normal(select, facts)).or_else(|| rules_1_normal(select, facts)),
            (4, Priority::Normal) => rules_2_normal(select, facts).or_else(|| rules_1_normal(select, facts)),
            _ => None,
        }
    }

    fn tasks(&self, state: StateId) -> usize {
        match state.0 {
            3 => 3,
            _ => 0,
        }
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state, board);
        if state.0 == 2 {
                board.put(1, Value::Whole(2_i64));
                board.put(2, Value::Whole(1_i64));
            }
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        if state.0 == 3 {
                level.required(0, || {
                    board.add(0, Value::Whole(1_i64), -1_f64);
                    Status::Succeeded
                });
                level.required(1, || {
                    board.add(1, Value::Whole(2_i64), -2_f64);
                    Status::Succeeded
                });
                let over = level.elapsed() >= 10_f64;
                level.required(2, || if over { Status::Succeeded } else { Status::Running });
            }
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts).or_else(|| into_5(facts))
}

fn into_1(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_2(facts)
}

fn into_2(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let facts = &facts.starting(&[(1, Value::Whole(2_i64)), (2, Value::Whole(1_i64))]);
    let paths = [into_3(facts), into_4(facts)];
    states_core::best(&paths, &[facts.value(1), facts.value(2)])
}

fn into_3(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let value = facts.value(0);
    if value.is_nan() || value < 1_f64 {
        return None;
    }
    Some(P3)
}

fn into_4(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P4)
}

fn into_5(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P5)
}

fn rules_1_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.outcome(1) == Status::Succeeded && let Some(go) = into_5(facts).and_then(|path| select.go(path, 1)) {
        return Some(go);
    }
    None
}

fn rules_2_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(0)) && let Some(go) = into_2(facts).and_then(|path| select.again(path, 2)) {
        return Some(go.by_event());
    }
    None
}

fn rules_3_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(1)) && let Some(go) = into_3(facts).and_then(|path| select.again(path, 3)) {
        return Some(go.by_event());
    }
    None
}

#[cfg(debug_assertions)]
fn reached(state: StateId, board: &Board) {
    let _held_0 = match board.value(0) {
        Some(states_core::Value::Whole(held)) => held,
        _ => 1_i64,
    };
    let _held_1 = match board.value(1) {
        Some(states_core::Value::Whole(held)) if state.0 != 2 => held,
        _ => 2_i64,
    };
    let _held_2 = match board.value(2) {
        Some(states_core::Value::Whole(held)) if state.0 != 2 => held,
        _ => 1_i64,
    };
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
        4 => {
            let _ = core::hint::black_box(4_u16);
        }
        5 => {
            let _ = core::hint::black_box(5_u16);
        }
        _ => {}
    }
}
}

pub mod tree_squad {
    use states_core::{Board, Compiled, EventId, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, Status, TreeCode, Value};

const P5: &[StateId] = &[StateId(0), StateId(1), StateId(2), StateId(3), StateId(4), StateId(5)];
const P6: &[StateId] = &[StateId(0), StateId(1), StateId(2), StateId(3), StateId(4), StateId(6)];
const P7: &[StateId] = &[StateId(0), StateId(1), StateId(2), StateId(7)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Squad"
    }

    fn hash(&self) -> u64 {
        7711466699181107968
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Squad", "Drill", "Drill/Shooter", "Drill/Work", "Drill/Work/Volley", "Drill/Work/Fire", "Drill/Work/Rest", "Drill/Idle"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &["Reload", "Restart", "Again"]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn variables(&self) -> &'static [(&'static str, Value)] {
        &[("Drill/ammo", Value::Whole(1_i64)), ("Drill/Work/eager", Value::Whole(2_i64)), ("Drill/Work/calm", Value::Whole(1_i64))]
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
            5 => Some(P5),
            6 => Some(P6),
            7 => Some(P7),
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
            (5, Priority::Critical) => rules_1_critical(select, facts),
            (5, Priority::Normal) => rules_5_normal(select, facts).or_else(|| rules_4_normal(select, facts)).or_else(|| rules_3_normal(select, facts)),
            (6, Priority::Critical) => rules_1_critical(select, facts),
            (6, Priority::Normal) => rules_4_normal(select, facts).or_else(|| rules_3_normal(select, facts)),
            (7, Priority::Critical) => rules_1_critical(select, facts),
            _ => None,
        }
    }

    fn tasks(&self, state: StateId) -> usize {
        match state.0 {
            5 => 3,
            _ => 0,
        }
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state, board);
        match state.0 {
            2 => {
                board.put(0, Value::Whole(1_i64));
            },
            4 => {
                board.put(1, Value::Whole(2_i64));
                board.put(2, Value::Whole(1_i64));
            },
            _ => {},
        }
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        if state.0 == 5 {
                level.required(0, || {
                    board.add(0, Value::Whole(1_i64), -1_f64);
                    Status::Succeeded
                });
                level.required(1, || {
                    board.add(1, Value::Whole(2_i64), -2_f64);
                    Status::Succeeded
                });
                let over = level.elapsed() >= 10_f64;
                level.required(2, || if over { Status::Succeeded } else { Status::Running });
            }
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts)
}

fn into_1(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_2(facts)
}

fn into_2(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let facts = &facts.starting(&[(0, Value::Whole(1_i64))]);
    into_3(facts).or_else(|| into_7(facts))
}

fn into_3(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_4(facts)
}

fn into_4(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let facts = &facts.starting(&[(1, Value::Whole(2_i64)), (2, Value::Whole(1_i64))]);
    let paths = [into_5(facts), into_6(facts)];
    states_core::best(&paths, &[facts.value(1), facts.value(2)])
}

fn into_5(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let value = facts.value(0);
    if value.is_nan() || value < 1_f64 {
        return None;
    }
    Some(P5)
}

fn into_6(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P6)
}

fn into_7(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P7)
}

fn rules_1_critical(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(0)) && let Some(go) = into_1(facts).and_then(|path| select.again(path, 1)) {
        return Some(go.by_event());
    }
    None
}

fn rules_3_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.outcome(3) == Status::Succeeded && let Some(go) = into_7(facts).and_then(|path| select.go(path, 3)) {
        return Some(go);
    }
    None
}

fn rules_4_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(1)) && let Some(go) = into_4(facts).and_then(|path| select.again(path, 4)) {
        return Some(go.by_event());
    }
    None
}

fn rules_5_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(2)) && let Some(go) = into_5(facts).and_then(|path| select.again(path, 5)) {
        return Some(go.by_event());
    }
    None
}

#[cfg(debug_assertions)]
fn reached(state: StateId, board: &Board) {
    let _held_0 = match board.value(0) {
        Some(states_core::Value::Whole(held)) if state.0 != 2 => held,
        _ => 1_i64,
    };
    let _held_1 = match board.value(1) {
        Some(states_core::Value::Whole(held)) if state.0 != 4 => held,
        _ => 2_i64,
    };
    let _held_2 = match board.value(2) {
        Some(states_core::Value::Whole(held)) if state.0 != 4 => held,
        _ => 1_i64,
    };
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
        4 => {
            let _ = core::hint::black_box(4_u16);
        }
        5 => {
            let _ = core::hint::black_box(5_u16);
        }
        6 => {
            let _ = core::hint::black_box(6_u16);
        }
        7 => {
            let _ = core::hint::black_box(7_u16);
        }
        _ => {}
    }
}
}

pub mod tree_warden {
    use states_core::{Board, Compiled, Facts, Failed, Level, Move, Operator, Priority, Reads, Selection, StateId, TagAsks, TreeCode};

const P1: &[StateId] = &[StateId(0), StateId(1)];
const P2: &[StateId] = &[StateId(0), StateId(2)];
const P3: &[StateId] = &[StateId(0), StateId(3)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Warden"
    }

    fn hash(&self) -> u64 {
        10228939922899286360
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Warden", "Ward", "Hide", "Rest"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &["Is.Armed", "Is.Hurt", "Is.Scared"]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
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

    fn tag_queries(&self) -> &'static [TagAsks] {
        &[TagAsks { operator: Operator::AllOf, tags: &[0], inner: &[TagAsks { operator: Operator::AnyOf, tags: &[1], inner: &[TagAsks { operator: Operator::NoneOf, tags: &[2], inner: &[] }] }] }, TagAsks { operator: Operator::NoneOf, tags: &[], inner: &[TagAsks { operator: Operator::AllOf, tags: &[0, 2], inner: &[] }] }]
    }

    fn held_effects(&self, state: StateId) -> &'static [&'static str] {
        match state.0 {
            1 => &["Ward"],
            _ => &[],
        }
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
        let _ = (priority, select, facts);
        None
    }

    fn tasks(&self, state: StateId) -> usize {
        let _ = state;
        0
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state);
        let _ = (state, board);
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        let _ = (state, level, board);
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts).or_else(|| into_2(facts)).or_else(|| into_3(facts))
}

fn into_1(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    if !facts.asks(0) {
        return None;
    }
    Some(P1)
}

fn into_2(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    if !facts.asks(1) {
        return None;
    }
    Some(P2)
}

fn into_3(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P3)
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

pub mod tree_gate {
    use states_core::{Board, Compiled, EventId, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, TreeCode};

const P1: &[StateId] = &[StateId(0), StateId(1)];
const P3: &[StateId] = &[StateId(0), StateId(2), StateId(3)];
const P4: &[StateId] = &[StateId(0), StateId(2), StateId(4)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Gate"
    }

    fn hash(&self) -> u64 {
        8960610513772673217
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Gate", "Outside", "Inside", "Porch", "Hall"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &["Is.Invited"]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &["Step", "Knock", "Reset"]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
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
            3 => Some(P3),
            4 => Some(P4),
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
            (3, Priority::Normal) => rules_3_normal(select, facts),
            (4, Priority::Normal) => rules_4_normal(select, facts),
            _ => None,
        }
    }

    fn tasks(&self, state: StateId) -> usize {
        let _ = state;
        0
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state);
        let _ = (state, board);
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        let _ = (state, level, board);
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts).or_else(|| into_2(facts))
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

fn above_4(facts: &Facts<'_>) -> Option<()> {
    if !facts.has(0) {
        return None;
    }
    Some(())
}

fn rules_1_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(0)) && above_4(facts).is_some() && let Some(go) = into_4(facts).and_then(|path| select.go(path, 2)) {
        return Some(go.by_event());
    }
    if select.event() == Some(EventId(1)) && let Some(go) = into_2(facts).and_then(|path| select.go(path, 1)) {
        return Some(go.by_event());
    }
    None
}

fn rules_3_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(0)) && above_4(facts).is_some() && let Some(go) = into_4(facts).and_then(|path| select.go(path, 2)) {
        return Some(go.by_event());
    }
    None
}

fn rules_4_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(2)) && let Some(go) = into_0(facts).and_then(|path| select.again(path, 0)) {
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
        4 => {
            let _ = core::hint::black_box(4_u16);
        }
        _ => {}
    }
}
}

pub mod tree_party {
    use states_core::{Board, Compiled, EventId, Facts, Failed, Level, Move, Priority, Reads, Selection, StateId, TreeCode};

const P3: &[StateId] = &[StateId(0), StateId(1), StateId(2), StateId(3)];
const P5: &[StateId] = &[StateId(0), StateId(1), StateId(2), StateId(4), StateId(5)];
const P6: &[StateId] = &[StateId(0), StateId(1), StateId(2), StateId(4), StateId(6)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Party"
    }

    fn hash(&self) -> u64 {
        18248572294355389968
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Party", "Room", "Room/Gate", "Room/Outside", "Room/Inside", "Room/Porch", "Room/Hall"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &["Is.Dressed", "Is.Invited"]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &["Step", "Knock", "Reset"]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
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
            3 => Some(P3),
            5 => Some(P5),
            6 => Some(P6),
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
            (3, Priority::Normal) => rules_3_normal(select, facts),
            (5, Priority::Normal) => rules_5_normal(select, facts),
            (6, Priority::Normal) => rules_6_normal(select, facts),
            _ => None,
        }
    }

    fn tasks(&self, state: StateId) -> usize {
        let _ = state;
        0
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state);
        let _ = (state, board);
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        let _ = (state, level, board);
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts)
}

fn into_1(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    if !facts.has(0) {
        return None;
    }
    into_2(facts)
}

fn into_2(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_3(facts).or_else(|| into_4(facts))
}

fn into_3(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P3)
}

fn into_4(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    if !facts.has(1) {
        return None;
    }
    into_5(facts).or_else(|| into_6(facts))
}

fn into_5(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P5)
}

fn into_6(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P6)
}

fn above_6(facts: &Facts<'_>) -> Option<()> {
    if !facts.has(1) {
        return None;
    }
    Some(())
}

fn rules_3_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(0)) && above_6(facts).is_some() && let Some(go) = into_6(facts).and_then(|path| select.go(path, 4)) {
        return Some(go.by_event());
    }
    if select.event() == Some(EventId(1)) && let Some(go) = into_4(facts).and_then(|path| select.go(path, 3)) {
        return Some(go.by_event());
    }
    None
}

fn rules_5_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(0)) && above_6(facts).is_some() && let Some(go) = into_6(facts).and_then(|path| select.go(path, 4)) {
        return Some(go.by_event());
    }
    None
}

fn rules_6_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(2)) && let Some(go) = into_2(facts).and_then(|path| select.again(path, 2)) {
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
        4 => {
            let _ = core::hint::black_box(4_u16);
        }
        5 => {
            let _ = core::hint::black_box(5_u16);
        }
        6 => {
            let _ = core::hint::black_box(6_u16);
        }
        _ => {}
    }
}
}

pub mod tree_lookout {
    use states_core::{Board, Compiled, Duty, EventId, Facts, Failed, Level, Move, Priority, Reads, Selection, Sight, StateId, TreeCode, Value};

const P2: &[StateId] = &[StateId(0), StateId(1), StateId(2)];
const P3: &[StateId] = &[StateId(0), StateId(1), StateId(3)];

pub struct Tree;

impl TreeCode for Tree {
    fn name(&self) -> &'static str {
        "Lookout"
    }

    fn hash(&self) -> u64 {
        7100117449350230266
    }

    fn state_names(&self) -> &'static [&'static str] {
        &["Lookout", "Watching", "Waiting", "Strike"]
    }

    fn tag_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn event_names(&self) -> &'static [&'static str] {
        &["Rest"]
    }

    fn task_names(&self) -> &'static [&'static str] {
        &[]
    }

    fn variables(&self) -> &'static [(&'static str, Value)] {
        &[("spot", Value::Place([0.0_f64; 3])), ("seen", Value::Flag(false)), ("distance", Value::Number(f64::MAX)), ("unseen", Value::Number(f64::MAX)), ("reach", Value::Number(2_f64))]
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
            (2, Priority::Normal) => rules_2_normal(select, facts),
            (3, Priority::Normal) => rules_3_normal(select, facts),
            _ => None,
        }
    }

    fn tasks(&self, state: StateId) -> usize {
        match state.0 {
            1 => 1,
            _ => 0,
        }
    }

    fn duty(&self, state: StateId, task: u8) -> Option<Duty> {
        match (state.0, task) {
            (1, 0) => Some(Duty::Watch("Flank", Sight { into: Some(0), seen: Some(1), distance: Some(2), unseen: Some(3) })),
            _ => None,
        }
    }

    fn enter(&self, state: StateId, board: &mut Board) {
        #[cfg(debug_assertions)]
        reached(state, board);
        if state.0 == 1 {
                board.open_duty(StateId(1), 0);
            }
    }

    fn tick(&self, state: StateId, level: &mut Level<'_, Failed>, board: &mut Board) {
        if state.0 == 1 {
                if level.every(0.25_f64) {
                    board.ask_again(StateId(1), 0);
                }
                board.add(3, Value::Number(f64::MAX), level.delta());
                let said = board.status(StateId(1), 0);
                level.required(0, || said);
            }
    }
}

fn into_0(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_1(facts)
}

fn into_1(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    into_2(facts).or_else(|| into_3(facts))
}

fn into_2(_: &Facts<'_>) -> Option<&'static [StateId]> {
    Some(P2)
}

fn into_3(facts: &Facts<'_>) -> Option<&'static [StateId]> {
    let held = facts.value(2) <= facts.value(4);
    if !held {
        return None;
    }
    Some(P3)
}

fn rules_2_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if let Some(go) = into_3(facts).and_then(|path| select.go(path, 2)) {
        return Some(go);
    }
    None
}

fn rules_3_normal(select: &mut Selection<'_, Compiled>, facts: &Facts<'_>) -> Option<Move<StateId>> {
    if select.event() == Some(EventId(0)) && let Some(go) = into_2(facts).and_then(|path| select.go(path, 2)) {
        return Some(go.by_event());
    }
    None
}

#[cfg(debug_assertions)]
fn reached(state: StateId, board: &Board) {
    let _held_1 = match board.value(1) {
        Some(states_core::Value::Flag(held)) => held,
        _ => false,
    };
    let _held_2 = match board.value(2) {
        Some(states_core::Value::Number(held)) => held,
        _ => 179769313486231570000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000_f64,
    };
    let _held_3 = match board.value(3) {
        Some(states_core::Value::Number(held)) => held,
        _ => 179769313486231570000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000_f64,
    };
    let _held_4 = match board.value(4) {
        Some(states_core::Value::Number(held)) => held,
        _ => 2_f64,
    };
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
pub static TREES: &[&dyn states_core::TreeCode] = &[&tree_guard::Tree, &tree_chest::Tree, &tree_scout::Tree, &tree_stalk::Tree, &tree_timer::Tree, &tree_bare::Tree, &tree_every::Tree, &tree_watch::Tree, &tree_door::Tree, &tree_counter::Tree, &tree_chooser::Tree, &tree_step::Tree, &tree_caller::Tree, &tree_hunt::Tree, &tree_nerves::Tree, &tree_triage::Tree, &tree_volley::Tree, &tree_shooter::Tree, &tree_squad::Tree, &tree_warden::Tree, &tree_gate::Tree, &tree_party::Tree, &tree_lookout::Tree];

pub mod query_flank {
    use states_core::query::{Context, Costs, Curve, Generator, Pick, Point, QueryCode, Space, Verdict, distance, raised, rise};

pub struct Query;

impl QueryCode for Query {
    fn name(&self) -> &'static str {
        "Flank"
    }

    fn hash(&self) -> u64 {
        15420967420590047629
    }

    fn space(&self) -> Space {
        Space::Volume
    }

    fn generator(&self) -> Generator {
        Generator::Cone { radius: 6_f64, half_angle: 45_f64.to_radians(), rings: 3, per_ring: 5 }
    }

    fn pick(&self) -> Pick {
        Pick::TopK(3)
    }

    fn mask(&self) -> u32 {
        2
    }

    fn about(&self) -> &'static str {
        "foes"
    }

    fn stages(&self) -> u8 {
        6
    }

    fn label(&self, stage: u8) -> &'static str {
        match stage {
            0 => "distance",
            1 => "free",
            2 => "visible",
            3 => "path",
            4 => "project",
            5 => "height",
            _ => "",
        }
    }

    fn cost(&self, stage: u8, costs: &Costs) -> u32 {
        match stage {
            1 => costs.overlap,
            2 => costs.ray,
            3 => costs.path,
            4 => costs.project,
            _ => costs.point,
        }
    }

    fn step(&self, stage: u8, at: &mut Point, context: &mut Context<'_>) -> Verdict {
        match stage {
            0 => Context::rated(distance(context.asked.target, at.at), 0_f64, 10_f64, Curve::Inverse, 1_f64),
            1 => context.free(at.at, 0.5_f64),
            2 => context.seen(raised(context.asked.target, 1.5_f64), raised(at.at, 0.5_f64)),
            3 => context.walked(context.asked.origin, at.at, 0_f64, 10_f64, Curve::Linear, 0.5_f64),
            4 => context.projected(at),
            5 => Context::rated(rise(context.asked.origin, at.at), -1_f64, 2_f64, Curve::Linear, 0_f64),
            _ => Verdict::Keep,
        }
    }
}
}

pub mod query_surround {
    use states_core::query::{Context, Costs, Curve, Generator, Pick, Point, QueryCode, Space, Verdict, distance};

pub struct Query;

impl QueryCode for Query {
    fn name(&self) -> &'static str {
        "Surround"
    }

    fn hash(&self) -> u64 {
        10736582549686137989
    }

    fn space(&self) -> Space {
        Space::Plane
    }

    fn generator(&self) -> Generator {
        Generator::Around { radius: 100_f64, per_target: 8 }
    }

    fn pick(&self) -> Pick {
        Pick::Best
    }

    fn mask(&self) -> u32 {
        2
    }

    fn about(&self) -> &'static str {
        "foes"
    }

    fn stages(&self) -> u8 {
        5
    }

    fn label(&self, stage: u8) -> &'static str {
        match stage {
            0 => "distance",
            1 => "free",
            2 => "visible",
            3 => "path",
            4 => "project",
            _ => "",
        }
    }

    fn cost(&self, stage: u8, costs: &Costs) -> u32 {
        match stage {
            1 => costs.overlap,
            2 => costs.ray,
            3 => costs.path,
            4 => costs.project,
            _ => costs.point,
        }
    }

    fn step(&self, stage: u8, at: &mut Point, context: &mut Context<'_>) -> Verdict {
        match stage {
            0 => Context::rated(distance(context.asked.origin, at.at), 0_f64, 1000_f64, Curve::Inverse, 1_f64),
            1 => context.free(at.at, 16_f64),
            2 => context.seen(context.asked.origin, at.at),
            3 => context.walked(context.asked.origin, at.at, 0_f64, 1000_f64, Curve::Linear, 0_f64),
            4 => context.projected(at),
            _ => Verdict::Keep,
        }
    }
}
}

pub mod query_blank {
    use states_core::query::{Context, Costs, Generator, Pick, Point, QueryCode, Space, Verdict};

pub struct Query;

impl QueryCode for Query {
    fn name(&self) -> &'static str {
        "Blank"
    }

    fn hash(&self) -> u64 {
        15719308724356567693
    }

    fn space(&self) -> Space {
        Space::Volume
    }

    fn generator(&self) -> Generator {
        Generator::Ring { radius: 4_f64, count: 8 }
    }

    fn pick(&self) -> Pick {
        Pick::Best
    }

    fn mask(&self) -> u32 {
        1
    }

    fn about(&self) -> &'static str {
        ""
    }

    fn stages(&self) -> u8 {
        0
    }

    fn label(&self, stage: u8) -> &'static str {
        let _ = stage;
        ""
    }

    fn cost(&self, stage: u8, costs: &Costs) -> u32 {
        let _ = stage;
        costs.point
    }

    fn step(&self, stage: u8, at: &mut Point, context: &mut Context<'_>) -> Verdict {
        let _ = (stage, at, context);
        Verdict::Keep
    }
}
}

pub mod query_near {
    use states_core::query::{Context, Costs, Curve, Generator, Pick, Point, QueryCode, Space, Verdict, distance, rise};

pub struct Query;

impl QueryCode for Query {
    fn name(&self) -> &'static str {
        "Near"
    }

    fn hash(&self) -> u64 {
        17928254601972626066
    }

    fn space(&self) -> Space {
        Space::Volume
    }

    fn generator(&self) -> Generator {
        Generator::Ring { radius: 4_f64, count: 8 }
    }

    fn pick(&self) -> Pick {
        Pick::Best
    }

    fn mask(&self) -> u32 {
        1
    }

    fn about(&self) -> &'static str {
        "targets"
    }

    fn stages(&self) -> u8 {
        2
    }

    fn label(&self, stage: u8) -> &'static str {
        match stage {
            0 => "distance",
            1 => "height",
            _ => "",
        }
    }

    fn cost(&self, stage: u8, costs: &Costs) -> u32 {
        let _ = stage;
        costs.point
    }

    fn step(&self, stage: u8, at: &mut Point, context: &mut Context<'_>) -> Verdict {
        match stage {
            0 => Context::rated(distance(context.asked.target, at.at), 0_f64, 10_f64, Curve::Linear, 1_f64),
            1 => Context::rated(rise(context.asked.origin, at.at), 0_f64, 10_f64, Curve::Linear, 1_f64),
            _ => Verdict::Keep,
        }
    }
}
}

pub mod query_spread {
    use states_core::query::{Context, Costs, Curve, Generator, Pick, Point, QueryCode, Space, Verdict, distance};

pub struct Query;

impl QueryCode for Query {
    fn name(&self) -> &'static str {
        "Spread"
    }

    fn hash(&self) -> u64 {
        17575628295049434229
    }

    fn space(&self) -> Space {
        Space::Volume
    }

    fn generator(&self) -> Generator {
        Generator::Annulus { inner: 2_f64, outer: 6_f64, rings: 3, per_ring: 8 }
    }

    fn pick(&self) -> Pick {
        Pick::RandomTop(25)
    }

    fn mask(&self) -> u32 {
        1
    }

    fn about(&self) -> &'static str {
        "targets"
    }

    fn stages(&self) -> u8 {
        1
    }

    fn label(&self, stage: u8) -> &'static str {
        match stage {
            0 => "distance",
            _ => "",
        }
    }

    fn cost(&self, stage: u8, costs: &Costs) -> u32 {
        let _ = stage;
        costs.point
    }

    fn step(&self, stage: u8, at: &mut Point, context: &mut Context<'_>) -> Verdict {
        match stage {
            0 => Context::rated(distance(context.asked.target, at.at), 0_f64, 10_f64, Curve::Square, 1_f64),
            _ => Verdict::Keep,
        }
    }
}
}

pub mod query_lattice {
    use states_core::query::{Context, Costs, Curve, Generator, Pick, Point, QueryCode, Space, Verdict, distance};

pub struct Query;

impl QueryCode for Query {
    fn name(&self) -> &'static str {
        "Lattice"
    }

    fn hash(&self) -> u64 {
        11679506714165683610
    }

    fn space(&self) -> Space {
        Space::Volume
    }

    fn generator(&self) -> Generator {
        Generator::Grid { spacing: 1_f64, half: 3 }
    }

    fn pick(&self) -> Pick {
        Pick::TopK(3)
    }

    fn mask(&self) -> u32 {
        1
    }

    fn about(&self) -> &'static str {
        "targets"
    }

    fn stages(&self) -> u8 {
        1
    }

    fn label(&self, stage: u8) -> &'static str {
        match stage {
            0 => "distance",
            _ => "",
        }
    }

    fn cost(&self, stage: u8, costs: &Costs) -> u32 {
        let _ = stage;
        costs.point
    }

    fn step(&self, stage: u8, at: &mut Point, context: &mut Context<'_>) -> Verdict {
        match stage {
            0 => Context::rated(distance(context.asked.target, at.at), 0_f64, 10_f64, Curve::Constant, 1_f64),
            _ => Verdict::Keep,
        }
    }
}
}

/// Every query of the game.
pub static QUERIES: &[&dyn states_core::query::QueryCode] = &[&query_flank::Query, &query_surround::Query, &query_blank::Query, &query_near::Query, &query_spread::Query, &query_lattice::Query];

pub fn state_tags(declarations: &mut gas_core::tags::TagDeclarations) -> Option<()> {
    match declarations.add("Can.Fight") {
        Ok(_) | Err(gas_core::tags::TagError::Duplicate) => {}
        Err(_) => return None,
    }
    match declarations.add("Has.Key") {
        Ok(_) | Err(gas_core::tags::TagError::Duplicate) => {}
        Err(_) => return None,
    }
    match declarations.add("Is.Armed") {
        Ok(_) | Err(gas_core::tags::TagError::Duplicate) => {}
        Err(_) => return None,
    }
    match declarations.add("Is.Dressed") {
        Ok(_) | Err(gas_core::tags::TagError::Duplicate) => {}
        Err(_) => return None,
    }
    match declarations.add("Is.Hurt") {
        Ok(_) | Err(gas_core::tags::TagError::Duplicate) => {}
        Err(_) => return None,
    }
    match declarations.add("Is.Invited") {
        Ok(_) | Err(gas_core::tags::TagError::Duplicate) => {}
        Err(_) => return None,
    }
    match declarations.add("Is.Scared") {
        Ok(_) | Err(gas_core::tags::TagError::Duplicate) => {}
        Err(_) => return None,
    }
    match declarations.add("State.Busy") {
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
    match declarations.add("State.Ready") {
        Ok(_) | Err(gas_core::tags::TagError::Duplicate) => {}
        Err(_) => return None,
    }
    Some(())
}
