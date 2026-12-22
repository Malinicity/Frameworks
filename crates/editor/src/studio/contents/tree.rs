//! The states of a state tree. Each change is one refactor of the whole tree,
//! so each is one step of history.

use crate::studio::Studio;
use visual::graph::SymbolId;
use visual::semantic::{Held, RulePriority, StateTree, TreeField, TreeState, TreeTask};

#[derive(Clone, Debug)]
pub enum Msg {
    /// Choose the state the fields are about.
    Open(usize),
    AddState,
    Remove,
    Shift(bool),
    /// A task of this kind: `game`, `wait`, `do` or `talk`.
    AddTask(&'static str),
    /// Another kind of condition or act, and the dialogue a task runs.
    PickAsks(&'static str),
    PickAct(usize, &'static str),
    Talk(usize, SymbolId),
    RemoveTask(usize),
    AddRule,
    RemoveRule(usize),
    Type(TreeField, String),
    Commit(TreeField),
    /// A word chosen for a field, which takes effect at once.
    Set(TreeField, &'static str),
    /// Choices made from a list take effect at once.
    When(usize, &'static str),
    To(usize, u16),
    Priority(usize, RulePriority),
}

#[derive(Default)]
pub struct State {
    /// The state the fields are about.
    pub open: usize,
    pub typed: Option<(TreeField, String)>,
}

impl State {
    /// What the field shows: what is typed in it, or else what `held` says.
    pub fn text(&self, part: TreeField, held: &TreeState) -> String {
        match &self.typed {
            Some((typed, text)) if *typed == part => text.clone(),
            _ => held.shown(part),
        }
    }
}

const NO_STATE: &str = "That state is gone";
const NO_PART: &str = "That part of the state is gone";

impl Studio {
    fn alter_tree(
        &mut self,
        status: &'static str,
        change: impl FnOnce(&mut StateTree) -> Result<(), &'static str>,
    ) -> bool {
        self.alter(status, |held| match held {
            Held::StateTree(tree) => change(tree),
            Held::Table(_) | Held::Timeline(_) | Held::Dialogue(_) => Ok(()),
        })
    }

    fn alter_state(
        &mut self,
        status: &'static str,
        change: impl FnOnce(&mut TreeState) -> Result<(), &'static str>,
    ) -> bool {
        let at = self.contents.tree.open;
        self.alter_tree(status, |tree| {
            change(tree.states.get_mut(at).ok_or(NO_STATE)?)
        })
    }

    /// Choose the state at `at`, and drop what was typed about another.
    fn open_state(&mut self, at: usize) {
        self.contents.tree.open = at;
        self.contents.tree.typed = None;
    }

    pub(super) fn tree_message(&mut self, message: Msg) {
        let open = self.contents.tree.open;
        match message {
            Msg::Open(at) => self.open_state(at),
            Msg::AddState => {
                let mut place = None;
                let added = self.alter_tree("State added", |tree| {
                    place = tree.add_child(open);
                    place
                        .map(|_| ())
                        .ok_or("A tree holds at most 128 states, eight deep")
                });
                if let Some(place) = place.filter(|_| added) {
                    self.open_state(place);
                }
            }
            Msg::Remove => {
                let held = self.content().and_then(|held| held.state_tree());
                let above = held.and_then(|tree| tree.states.get(open)?.parent);
                let removed = self.alter_tree("State deleted · Ctrl+Z restores it", |tree| {
                    tree.remove(open).then_some(()).ok_or("The root stays")
                });
                if let Some(above) = above.filter(|_| removed) {
                    self.open_state(usize::from(above));
                }
            }
            Msg::Shift(up) => {
                let mut place = None;
                let moved = self.alter_tree("State moved", |tree| {
                    place = tree.shift(open, up);
                    place.map(|_| ()).ok_or("There is no state to pass there")
                });
                if let Some(place) = place.filter(|_| moved) {
                    self.open_state(place);
                }
            }
            Msg::AddTask(kind) => {
                self.alter_state("Task added", |state| {
                    state.add_task(kind);
                    Ok(())
                });
            }
            Msg::RemoveTask(at) => {
                self.contents.tree.typed = None;
                self.alter_state("Task deleted · Ctrl+Z restores it", |state| {
                    let held = (at < state.tasks.len()).then(|| state.tasks.remove(at));
                    held.map(|_| ()).ok_or(NO_PART)
                });
            }
            Msg::PickAsks(word) => {
                self.contents.tree.typed = None;
                self.alter_state("Condition changed", |state| state.pick_asks(word));
            }
            Msg::PickAct(at, word) => {
                self.contents.tree.typed = None;
                self.alter_state("Action changed", |state| state.pick_act(at, word));
            }
            Msg::Talk(at, dialogue) => {
                self.alter_state("Dialogue chosen", |state| {
                    let held = state.tasks.get_mut(at).ok_or(NO_PART)?;
                    *held = TreeTask::Talk(Some(dialogue));
                    Ok(())
                });
            }
            Msg::AddRule => {
                self.alter_state("Rule added", |state| {
                    state.add_rule();
                    Ok(())
                });
            }
            Msg::RemoveRule(at) => {
                self.contents.tree.typed = None;
                self.alter_state("Rule deleted · Ctrl+Z restores it", |state| {
                    let held = (at < state.rules.len()).then(|| state.rules.remove(at));
                    held.map(|_| ()).ok_or(NO_PART)
                });
            }
            Msg::Type(part, text) => self.contents.tree.typed = Some((part, text)),
            Msg::Commit(part) => {
                let typed = self.contents.tree.typed.take();
                let Some((_, text)) = typed.filter(|(held, _)| *held == part) else {
                    return;
                };
                if !self.alter_state("State changed", |state| state.set(part, &text)) {
                    // What was refused stays typed, beside the reason.
                    self.contents.tree.typed = Some((part, text));
                }
            }
            Msg::Set(part, word) => {
                self.alter_state("State changed", |state| state.set(part, word));
            }
            Msg::When(at, word) => {
                self.contents.tree.typed = None;
                self.alter_state("Rule changed", |state| state.pick_when(at, word));
            }
            Msg::To(at, to) => {
                self.alter_state("Rule changed", |state| {
                    state.rules.get_mut(at).ok_or(NO_PART)?.to = to;
                    Ok(())
                });
            }
            Msg::Priority(at, priority) => {
                self.alter_state("Rule changed", |state| {
                    state.rules.get_mut(at).ok_or(NO_PART)?.priority = priority;
                    Ok(())
                });
            }
        }
    }
}
