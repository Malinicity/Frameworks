//! The states of a state tree. Each change is one refactor of the whole tree,
//! so each is one step of history.

use crate::studio::{DockTab, Studio};
use visual::graph::SymbolId;
use visual::semantic::{
    Held, RulePriority, StateTree, TreeField, TreeLink, TreePick, TreeScore, TreeState, TreeTask,
    TreeVariable, VariablePart,
};

/// What is being typed: a part of the open state, or of a variable.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Typed {
    Field(TreeField),
    Variable(usize, VariablePart),
}

#[derive(Clone, Debug)]
pub enum Msg {
    /// Choose the state the fields are about.
    Open(usize),
    AddState,
    Remove,
    Shift(bool),
    /// A task of this kind: `game`, `wait`, `do`, `talk` or `query`.
    AddTask(&'static str),
    /// Another kind of condition or act, and the dialogue or query a task runs.
    PickAsks(&'static str),
    PickAct(usize, &'static str),
    Talk(usize, SymbolId),
    Query(usize, SymbolId),
    RemoveTask(usize),
    /// Whether the state can do without the task, the other way around.
    Optional(usize),
    AddRule,
    RemoveRule(usize),
    /// Change places of a rule or a task with the one before or after it.
    ShiftRule(usize, bool),
    ShiftTask(usize, bool),
    Type(TreeField, String),
    Commit(TreeField),
    /// A word chosen for a field, which takes effect at once.
    Set(TreeField, &'static str),
    /// Choices made from a list take effect at once.
    When(usize, &'static str),
    To(usize, u16),
    Priority(usize, RulePriority),
    /// Whether a rule enters again a target that is active already.
    Reselect(usize, bool),
    AddVariable,
    RemoveVariable(usize),
    PickKind(usize, &'static str),
    TypeVariable(usize, VariablePart, String),
    CommitVariable(usize, VariablePart),
    /// The variable the open state needs, or none.
    PickNeeds(Option<u16>),
    /// A task that sets a variable.
    AddWrite(u16),
    /// A task that activates an ability on the actor of a variable.
    AddAim(u16),
    /// Which actor variable such a task aims at.
    PickTarget(usize, u16),
    /// Which variable a task writes, and whether it adds to it.
    PickWrite(usize, u16, bool),
    /// The place variable a query task writes into.
    PickInto(usize, Option<u16>),
    /// How the open state chooses among its children.
    PickChildren(TreePick),
    /// Where the open state's score comes from, and the variable it takes.
    PickScore(&'static str),
    ScoreVariable(u16),
    /// The tree the open state runs, or none.
    PickRuns(Option<SymbolId>),
    /// Which of ours a variable of the linked tree is, or its own.
    PickUse(Box<str>, Option<u16>),
    /// Whether a debug run stops when the open state is entered.
    Breakpoint(bool),
}

#[derive(Default)]
pub struct State {
    /// The state the fields are about.
    pub open: usize,
    /// Its identity, or zero until it is read from the tree.
    kept: u32,
    pub typed: Option<(Typed, String)>,
}

impl State {
    /// Keep the choice on the same state, wherever a change, an undo or a
    /// redo has put it. The root is chosen when that state is gone.
    pub(super) fn follow(&mut self, states: &[TreeState]) {
        let unnumbered = |at: usize| states.get(at).is_some_and(|state| state.id == 0);
        let found = match self.kept {
            0 => Some(self.open),
            kept => {
                let found = states.iter().position(|state| state.id == kept);
                // An undo can reach a tree from before its states were numbered.
                found.or(unnumbered(self.open).then_some(self.open))
            }
        };
        match found.filter(|at| *at < states.len()) {
            Some(at) => self.open = at,
            None => {
                self.open = 0;
                self.typed = None;
            }
        }
        self.kept = states.get(self.open).map_or(0, |state| state.id);
    }

    /// What the field shows: what is typed in it, or else what `held` says.
    pub fn text(&self, part: TreeField, held: &TreeState) -> String {
        match &self.typed {
            Some((Typed::Field(typed), text)) if *typed == part => text.clone(),
            _ => held.shown(part),
        }
    }

    /// The same for a part of a variable.
    pub fn variable_text(&self, at: usize, part: VariablePart, held: &TreeVariable) -> String {
        match (&self.typed, part) {
            (Some((Typed::Variable(typed, of), text)), _) if (*typed, *of) == (at, part) => {
                text.clone()
            }
            (_, VariablePart::Name) => held.name.to_string(),
            (_, VariablePart::Start) => held.start.shown(),
            (_, VariablePart::Over) => held.start.over_shown().into_iter().collect(),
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
            Held::Table(_)
            | Held::Timeline(_)
            | Held::Dialogue(_)
            | Held::Query(_)
            | Held::Widget(_)
            | Held::Animation(_) => Ok(()),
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

    /// Show the state at `at` of the tree that is chosen, in its panel.
    pub(in crate::studio) fn show_state(&mut self, at: u32) {
        let held = self.content().and_then(|held| held.state_tree());
        let states = held.map_or(0, |tree| tree.states.len());
        let Some(at) = usize::try_from(at).ok().filter(|at| *at < states) else {
            self.status = NO_STATE;
            return;
        };
        self.open_state(at);
        self.dock = DockTab::StateTree;
        self.diagnostics = true;
    }

    /// Choose the state at `at`, and drop what was typed about another.
    fn open_state(&mut self, at: usize) {
        self.contents.tree.open = at;
        self.contents.tree.kept = 0;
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
                    state.remove_task(at).then_some(()).ok_or(NO_PART)
                });
            }
            Msg::Optional(at) => {
                self.alter_state("Task changed", |state| {
                    state.toggle_optional(at);
                    Ok(())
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
            Msg::Query(at, query) => {
                self.alter_state("Query chosen", |state| {
                    let held = state.tasks.get_mut(at).ok_or(NO_PART)?;
                    let into = match held {
                        TreeTask::Query(_, into) => *into,
                        _ => None,
                    };
                    *held = TreeTask::Query(Some(query), into);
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
            Msg::ShiftRule(at, up) => {
                self.contents.tree.typed = None;
                self.alter_state("Rule moved", |state| {
                    state.shift_rule(at, up).then_some(()).ok_or(NO_PART)
                });
            }
            Msg::ShiftTask(at, up) => {
                self.contents.tree.typed = None;
                self.alter_state("Task moved", |state| {
                    state.shift_task(at, up).then_some(()).ok_or(NO_PART)
                });
            }
            Msg::Type(part, text) => self.contents.tree.typed = Some((Typed::Field(part), text)),
            Msg::Commit(part) => {
                let typed = self.contents.tree.typed.take();
                let Some((_, text)) = typed.filter(|(held, _)| *held == Typed::Field(part)) else {
                    return;
                };
                if !self.alter_state("State changed", |state| state.set(part, &text)) {
                    // What was refused stays typed, beside the reason.
                    self.contents.tree.typed = Some((Typed::Field(part), text));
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
            Msg::Reselect(at, reselect) => {
                self.alter_state("Rule changed", |state| {
                    state.rules.get_mut(at).ok_or(NO_PART)?.reselect = reselect;
                    Ok(())
                });
            }
            message @ (Msg::AddVariable
            | Msg::RemoveVariable(_)
            | Msg::PickKind(..)
            | Msg::TypeVariable(..)
            | Msg::CommitVariable(..)) => self.variable_message(message),
            Msg::PickNeeds(variable) => {
                self.contents.tree.typed = None;
                self.alter_state("Condition changed", |state| state.pick_needs(variable));
            }
            Msg::AddAim(variable) => {
                self.alter_state("Task added", |state| {
                    state.add_aim(variable);
                    Ok(())
                });
            }
            Msg::PickTarget(at, variable) => {
                self.alter_state("Task changed", |state| state.pick_target(at, variable));
            }
            Msg::AddWrite(variable) => {
                self.alter_state("Task added", |state| state.add_write(variable));
            }
            Msg::PickWrite(at, variable, add) => {
                self.alter_state("Task changed", |state| state.pick_write(at, variable, add));
            }
            Msg::PickInto(at, variable) => {
                self.alter_state("Task changed", |state| state.pick_into(at, variable));
            }
            Msg::PickChildren(pick) => {
                self.alter_state("State changed", |state| {
                    state.pick = pick;
                    Ok(())
                });
            }
            Msg::PickScore(word) => self.pick_score(word),
            Msg::ScoreVariable(variable) => {
                self.alter_state("State changed", |state| {
                    state.score = TreeScore::Variable(variable);
                    Ok(())
                });
            }
            Msg::PickRuns(tree) => {
                self.alter_state("State changed", |state| {
                    if state.runs.as_ref().map(|link| link.tree) != tree {
                        state.runs = tree.map(TreeLink::new);
                    }
                    Ok(())
                });
            }
            Msg::PickUse(name, of) => {
                self.alter_state("Variable bound", |state| {
                    state.runs.as_mut().ok_or(NO_PART)?.bind(&name, of);
                    Ok(())
                });
            }
            Msg::Breakpoint(stop) => {
                self.alter_state("Breakpoint changed", |state| {
                    state.breakpoint = stop;
                    state.trigger = state.trigger.take().filter(|_| stop);
                    Ok(())
                });
            }
        }
    }
}

impl Studio {
    /// A variable score starts from the first number variable there is.
    fn pick_score(&mut self, word: &'static str) {
        let held = self.content().and_then(|held| held.state_tree());
        let first = held.and_then(|tree| {
            let mut variables = (0u16..).zip(&tree.variables);
            variables.find(|(_, held)| held.start.is_number() && !held.start.is_read())
        });
        let Some(first) = first
            .map(|(at, _)| at)
            .or((word != "variable").then_some(0))
        else {
            self.status = "The tree has no number variable to score by";
            return;
        };
        self.contents.tree.typed = None;
        self.alter_state("State changed", |state| state.pick_score(word, first));
    }

    fn variable_message(&mut self, message: Msg) {
        match message {
            Msg::AddVariable => {
                self.alter_tree("Variable added", |tree| {
                    let added = tree.add_variable("number");
                    added.map(|_| ()).ok_or("A tree holds at most 32 variables")
                });
            }
            Msg::RemoveVariable(at) => {
                self.contents.tree.typed = None;
                self.alter_tree("Variable deleted · Ctrl+Z restores it", |tree| {
                    tree.remove_variable(at)
                        .then_some(())
                        .ok_or("That variable is gone")
                });
            }
            Msg::PickKind(at, word) => {
                self.contents.tree.typed = None;
                self.alter_tree("Variable changed", |tree| tree.pick_kind(at, word));
            }
            Msg::TypeVariable(at, part, text) => {
                self.contents.tree.typed = Some((Typed::Variable(at, part), text));
            }
            Msg::CommitVariable(at, part) => {
                let typed = self.contents.tree.typed.take();
                let wanted = Typed::Variable(at, part);
                let Some((_, text)) = typed.filter(|(held, _)| *held == wanted) else {
                    return;
                };
                let change = |tree: &mut StateTree| tree.set_variable(at, part, &text);
                if !self.alter_tree("Variable changed", change) {
                    self.contents.tree.typed = Some((wanted, text));
                }
            }
            _ => {}
        }
    }
}
