//! A hierarchical state tree as its states in the order they are read: each
//! under one of the ones before it, so a subtree is a run. The compiler writes
//! it as the Rust of the state tree runtime; nothing here is run.

mod admit;
mod asks;
mod choose;
mod compare;
mod edit;
mod fields;
mod identity;
mod inputs;
mod link;
mod tasks;
mod variables;
mod watch;

pub use asks::{TAG_ASKS, TagAsk, TagGroup};
pub use choose::{PICKS_OF_CHILD, SCORES, TreePick, TreeScore, Weight};
pub use compare::{Amount, Compare, MAX_STATE_COMPARES, TreeCompare};
pub use fields::{ActPart, AskPart, PRIORITIES, TreeField, WHENS};
pub use inputs::{GameTask, MAX_TASK_VALUES};
pub use link::{TreeLink, TreeUse};
pub use variables::{
    MAX_TREE_VARIABLES, TreeNeed, TreeValue, TreeVariable, VARIABLE_KINDS, VariablePart,
};
pub use watch::{Watch, WatchPart};

use super::{Act, CellRef, Check, ContentError, RowRef};
use crate::graph::{Float, SymbolId, Trigger};
use std::collections::BTreeSet;

pub const MAX_STATES: usize = 128;
/// States active at once, the same the runtime holds.
pub const MAX_TREE_DEPTH: usize = 8;
pub const MAX_STATE_RULES: usize = 16;
pub const MAX_STATE_TASKS: usize = 8;
/// Task slots of one path, the same the runtime holds.
pub const MAX_PATH_TASKS: usize = 16;
pub const MAX_STATE_TAGS: usize = 8;
const MAX_STATE_NAME: usize = 64;
/// The place that says what was pointed at is gone.
pub const REMOVED: u16 = u16::MAX;

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct StateTree {
    /// The first is the root.
    pub states: Vec<TreeState>,
    /// Local values each run starts from.
    pub variables: Vec<TreeVariable>,
    /// The last identity given to a part of it; see `number`.
    pub issued: u32,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TreeState {
    /// Which state this is, wherever it is moved; zero before it is given one.
    pub id: u32,
    pub name: Box<str>,
    /// The state it is in, one of the ones before it; only the root has none.
    pub parent: Option<u16>,
    /// Tags asked of the actor for the state to be chosen; empty asks nothing.
    pub requires: Vec<Box<str>>,
    /// Whether it must hold all of them, any of them or none of them.
    pub matching: TagAsk,
    /// Conditions nested among those tags, matched as they are.
    pub groups: Vec<TagGroup>,
    /// What must also hold for the state to be chosen.
    pub asks: Check,
    /// A variable it needs for the state to be chosen.
    pub needs: Option<TreeNeed>,
    /// Further conditions, folded after `needs`.
    pub compares: Vec<TreeCompare>,
    /// How it chooses among its children.
    pub pick: TreePick,
    /// Its chances when its parent draws by weight.
    pub weight: Weight,
    /// What it is worth when its parent takes the highest.
    pub score: TreeScore,
    /// Another tree it runs as its only child.
    pub runs: Option<TreeLink>,
    /// Whether a debug run stops when it is entered.
    pub breakpoint: bool,
    /// What that breakpoint does beyond stopping, as a node's does; a value it
    /// reads is the variable of this tree with that identity.
    pub trigger: Option<Box<Trigger>>,
    /// Tags the actor holds while the state is active.
    pub tags: Vec<Box<str>>,
    /// Effects of the game that only grant tags, held the same way, by name.
    pub effects: Vec<Box<str>>,
    pub tasks: Vec<TreeTask>,
    /// Which each task is, by place.
    pub task_ids: Vec<u32>,
    /// The tasks the state can do without, a bit for each by place.
    pub optional: u8,
    pub rules: Vec<TreeRule>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TreeTask {
    /// Succeeds once the state has been active this many seconds.
    Wait(Float),
    /// The same, with the seconds of a table cell.
    WaitFor(CellRef),
    /// Waits these seconds give or take the second value, never below zero,
    /// drawn each time the state is entered. Each is a number or a cell.
    WaitAbout(Amount, Amount),
    /// Runs until the game says how it went, by its name.
    Game(GameTask),
    /// Asks another system for this once, as a beat of a dialogue does, and
    /// succeeds or fails with it.
    Do(Act),
    /// Runs a dialogue and succeeds when it ends. None chosen yet.
    Talk(Option<SymbolId>),
    /// Looks for places and succeeds when it finds one, writing the best into a
    /// place variable when one is chosen. None chosen yet.
    Query(Option<SymbolId>, Option<u16>),
    /// The same query, asked again while the state is active.
    Watch(Watch),
    /// Activates an ability on the actor a variable holds, once, as an event
    /// of the tag of this row.
    Aim {
        ability: RowRef,
        event: RowRef,
        target: u16,
    },
    /// Sets a variable, or adds to it, once, and succeeds.
    Write {
        variable: u16,
        add: bool,
        value: Float,
    },
}

/// When to leave for another state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TreeWhen {
    Tick,
    /// Once the state has been active this many seconds.
    After(Float),
    /// The same, with the seconds of a table cell.
    AfterCell(CellRef),
    Event(Box<str>),
    Succeeded,
    Failed,
    /// At once after arriving, before any task runs.
    Now,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RulePriority {
    Critical,
    High,
    #[default]
    Normal,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TreeRule {
    /// Which rule this is.
    pub id: u32,
    pub when: TreeWhen,
    pub to: u16,
    pub priority: RulePriority,
    /// Whether a target that is active already is left and entered again. A
    /// rule without it is passed over then, and the next one is asked.
    pub reselect: bool,
}

impl StateTree {
    /// A tree of one root state.
    pub fn new() -> Self {
        let root = TreeState {
            name: "Root".into(),
            ..TreeState::default()
        };
        Self {
            states: vec![root],
            variables: Vec::new(),
            issued: 0,
        }
    }

    /// Levels from the root to the state at `at`, one for the root.
    pub fn depth(&self, at: usize) -> usize {
        let mut depth = 0;
        let mut held = self.states.get(at);
        while let Some(state) = held {
            depth += 1;
            let above = state.parent.map(usize::from);
            held = above
                .filter(|_| depth <= MAX_STATES)
                .and_then(|at| self.states.get(at));
        }
        depth
    }

    /// The end of the subtree of `at`: the first state after it not under it.
    pub fn end(&self, at: usize) -> usize {
        let depth = self.depth(at);
        let after = self.states.iter().enumerate().skip(at + 1);
        let mut out = after.filter(|(next, _)| self.depth(*next) <= depth);
        out.next().map_or(self.states.len(), |(next, _)| next)
    }

    pub fn admit(&self) -> Result<(), ContentError> {
        if self.states.len() > MAX_STATES {
            return Err(ContentError::TooManyStates);
        }
        self.admit_order()?;
        if !self.admit_variables() {
            return Err(ContentError::StateVariable);
        }
        if !self.admit_identities() {
            return Err(ContentError::StateId);
        }
        let mut names = BTreeSet::new();
        for (at, state) in self.states.iter().enumerate() {
            let name = &*state.name;
            let written = name.chars().count() <= MAX_STATE_NAME;
            if name.is_empty() || !written || name.chars().any(char::is_control) {
                return Err(ContentError::StateName);
            }
            if !names.insert(name) {
                return Err(ContentError::RepeatedState);
            }
            if self.depth(at) > MAX_TREE_DEPTH {
                return Err(ContentError::StateDepth);
            }
            let parent = state.parent.and_then(|at| self.states.get(usize::from(at)));
            if parent.is_some_and(|parent| parent.runs.is_some()) {
                return Err(ContentError::StateRuns);
            }
            state.admit(self.states.len())?;
            let mut slots = 0;
            let mut held = Some(state);
            while let Some(state) = held {
                slots += state.tasks.len();
                held = state.parent.and_then(|at| self.states.get(usize::from(at)));
            }
            if slots > MAX_PATH_TASKS {
                return Err(ContentError::StateTasks);
            }
        }
        Ok(())
    }

    fn tasks(&self) -> impl Iterator<Item = &TreeTask> {
        self.states.iter().flat_map(|state| &state.tasks)
    }

    /// The dialogues and queries its tasks run and the trees its states run.
    pub(crate) fn named(&self) -> impl Iterator<Item = SymbolId> {
        let linked = self.states.iter().filter_map(|state| state.runs.as_ref());
        let run = self.tasks().filter_map(|task| match task {
            TreeTask::Talk(id) | TreeTask::Query(id, _) => *id,
            TreeTask::Watch(watch) => watch.query,
            TreeTask::Wait(_)
            | TreeTask::WaitFor(_)
            | TreeTask::WaitAbout(..)
            | TreeTask::Game(_)
            | TreeTask::Do(_)
            | TreeTask::Aim { .. }
            | TreeTask::Write { .. } => None,
        });
        linked.map(|link| link.tree).chain(run)
    }

    /// The same with what it runs by their new identities.
    pub fn renamed(&mut self, symbol: &impl Fn(SymbolId) -> SymbolId) {
        for state in &mut self.states {
            if let Some(link) = &mut state.runs {
                link.tree = symbol(link.tree);
            }
            for task in &mut state.tasks {
                if let TreeTask::Talk(Some(id))
                | TreeTask::Query(Some(id), _)
                | TreeTask::Watch(Watch {
                    query: Some(id), ..
                }) = task
                {
                    *id = symbol(*id);
                }
            }
        }
    }

    /// The root first, and every other one under a state of the path that
    /// leads to the one before it.
    fn admit_order(&self) -> Result<(), ContentError> {
        let mut path: Vec<usize> = Vec::new();
        for (at, state) in self.states.iter().enumerate() {
            match state.parent.map(usize::from) {
                None if at == 0 => {}
                Some(parent) => {
                    let found = path.iter().position(|held| *held == parent);
                    path.truncate(found.ok_or(ContentError::StateOrder)? + 1);
                }
                None => return Err(ContentError::StateOrder),
            }
            path.push(at);
        }
        if path.is_empty() {
            return Err(ContentError::StateOrder);
        }
        Ok(())
    }
}

/// Whether a text is a tag: words that start with a capital, joined by dots,
/// as the tag table of the game holds them.
fn is_tag(name: &str) -> bool {
    name.split('.').all(|word| {
        let mut characters = word.chars();
        let first = characters.next();
        first.is_some_and(|first| first.is_ascii_uppercase())
            && characters.all(|character| character.is_ascii_alphanumeric())
    })
}

/// Whether a text names a task or an event.
fn is_word(name: &str) -> bool {
    !name.is_empty()
        && name.chars().count() <= MAX_STATE_NAME
        && !name.chars().any(char::is_control)
}

impl TreeState {
    fn admit(&self, states: usize) -> Result<(), ContentError> {
        let requires = asks::admitted(&self.requires, &self.groups);
        let tags = self.tags.len() <= MAX_STATE_TAGS && self.tags.iter().all(|tag| is_tag(tag));
        let effects =
            self.effects.len() <= MAX_STATE_TAGS && self.effects.iter().all(|name| is_word(name));
        if !(requires && tags && effects) {
            return Err(ContentError::StateTag);
        }
        if !self.asks.row().is_none_or(RowRef::admitted) {
            return Err(ContentError::StateAsks);
        }
        if let TreeScore::Attribute(row) = &self.score
            && !row.admitted()
        {
            return Err(ContentError::StateAsks);
        }
        let ready = matches!(
            self.asks,
            Check::Quest {
                state: Check::READY,
                ..
            }
        );
        if ready || matches!(self.asks, Check::Tag { .. } | Check::Number { .. }) {
            return Err(ContentError::StateAsks);
        }
        let task = |task: &TreeTask| match task {
            TreeTask::Wait(seconds) => seconds.get() >= 0.0,
            TreeTask::Game(game) => {
                let mut values = game.values.iter();
                let told = values.all(|value| !matches!(value, Amount::Variable(_)));
                is_word(&game.name) && game.values.len() <= MAX_TASK_VALUES && told
            }
            TreeTask::WaitAbout(seconds, deviation) => {
                [seconds, deviation].into_iter().all(|held| match held {
                    Amount::Fixed(value) => value.get() >= 0.0,
                    Amount::Cell(_) => true,
                    Amount::Variable(_) => false,
                })
            }
            TreeTask::Watch(watch) => watch.timed(),
            TreeTask::Do(act) => act.admit(),
            TreeTask::Aim { ability, event, .. } => ability.admitted() && event.admitted(),
            TreeTask::Talk(_)
            | TreeTask::Query(..)
            | TreeTask::Write { .. }
            | TreeTask::WaitFor(_) => true,
        };
        if self.compares.len() > MAX_STATE_COMPARES {
            return Err(ContentError::StateAsks);
        }
        if self.tasks.len() > MAX_STATE_TASKS || !self.tasks.iter().all(task) {
            return Err(ContentError::StateTasks);
        }
        if u16::from(self.optional) >> self.tasks.len() != 0 {
            return Err(ContentError::StateTasks);
        }
        let rule = |rule: &TreeRule| {
            let when = match &rule.when {
                TreeWhen::After(seconds) => seconds.get() >= 0.0,
                TreeWhen::Event(name) => is_word(name),
                TreeWhen::AfterCell(_)
                | TreeWhen::Tick
                | TreeWhen::Succeeded
                | TreeWhen::Failed
                | TreeWhen::Now => true,
            };
            when && (usize::from(rule.to) < states || rule.to == REMOVED)
        };
        if self.rules.len() > MAX_STATE_RULES || !self.rules.iter().all(rule) {
            return Err(ContentError::StateRule);
        }
        Ok(())
    }
}
