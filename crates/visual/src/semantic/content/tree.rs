//! A hierarchical state tree as its states in the order they are read: each
//! under one of the ones before it, so a subtree is a run. The compiler writes
//! it as the Rust of the state tree runtime; nothing here is run.

mod edit;

pub use edit::{ActPart, AskPart, PRIORITIES, TreeField, WHENS};

use super::{Act, Check, ContentError};
use crate::graph::{Float, SymbolId};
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

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct StateTree {
    /// The first is the root.
    pub states: Vec<TreeState>,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct TreeState {
    pub name: Box<str>,
    /// The state it is in, one of the ones before it; only the root has none.
    pub parent: Option<u16>,
    /// A tag the actor needs for the state to be chosen; empty for none.
    pub requires: Box<str>,
    /// What must also hold for the state to be chosen.
    pub asks: Check,
    /// Tags the actor holds while the state is active.
    pub tags: Vec<Box<str>>,
    pub tasks: Vec<TreeTask>,
    pub rules: Vec<TreeRule>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TreeTask {
    /// Succeeds once the state has been active this many seconds.
    Wait(Float),
    /// Runs until the game says how it went, by this name.
    Game(Box<str>),
    /// Asks another system for this once, as a beat of a dialogue does, and
    /// succeeds or fails with it.
    Do(Act),
    /// Runs a dialogue and succeeds when it ends. None chosen yet.
    Talk(Option<SymbolId>),
}

/// When to leave for another state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum TreeWhen {
    Tick,
    /// Once the state has been active this many seconds.
    After(Float),
    Event(Box<str>),
    Succeeded,
    Failed,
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
    pub when: TreeWhen,
    pub to: u16,
    pub priority: RulePriority,
}

impl StateTree {
    /// A tree of one root state.
    pub fn new() -> Self {
        let root = TreeState {
            name: "Root".into(),
            ..TreeState::default()
        };
        Self { states: vec![root] }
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

    /// Whether a state runs the dialogue with this identity.
    pub fn talks(&self, target: SymbolId) -> bool {
        self.tasks()
            .any(|task| *task == TreeTask::Talk(Some(target)))
    }

    /// The same with the dialogues it runs by their new identities.
    pub fn renamed(&mut self, symbol: &impl Fn(SymbolId) -> SymbolId) {
        for state in &mut self.states {
            for task in &mut state.tasks {
                if let TreeTask::Talk(Some(id)) = task {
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
        let requires = self.requires.is_empty() || is_tag(&self.requires);
        let tags = self.tags.len() <= MAX_STATE_TAGS && self.tags.iter().all(|tag| is_tag(tag));
        if !(requires && tags) {
            return Err(ContentError::StateTag);
        }
        let task = |task: &TreeTask| match task {
            TreeTask::Wait(seconds) => seconds.get() >= 0.0,
            TreeTask::Game(name) => is_word(name),
            TreeTask::Do(act) => act.admit(),
            TreeTask::Talk(_) => true,
        };
        if self.tasks.len() > MAX_STATE_TASKS || !self.tasks.iter().all(task) {
            return Err(ContentError::StateTasks);
        }
        let rule = |rule: &TreeRule| {
            let when = match &rule.when {
                TreeWhen::After(seconds) => seconds.get() >= 0.0,
                TreeWhen::Event(name) => is_word(name),
                TreeWhen::Tick | TreeWhen::Succeeded | TreeWhen::Failed => true,
            };
            when && usize::from(rule.to) < states
        };
        if self.rules.len() > MAX_STATE_RULES || !self.rules.iter().all(rule) {
            return Err(ContentError::StateRule);
        }
        Ok(())
    }
}
