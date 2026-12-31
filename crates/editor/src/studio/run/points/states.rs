//! The breakpoint of a state: where it is kept in its tree, what it can read
//! and how it is changed. What it does is what a node's does, and is written,
//! judged and listed the same way.

use super::Standing;
use crate::studio::Studio;
use crate::studio::build::Target;
use crate::studio::run::judge::found;
use crate::studio::run::sites::Entered;
use visual::authoring::Refactor;
use visual::graph::{DataType, SymbolId, Trigger, can_be_read};
use visual::semantic::{Held, StateTree, TreeState, TreeValue, TreeVariable};

const GONE_STATE: &str = "The state is gone";
const NOT_HELD: &str = "the game does not hold what it reads where this state is entered";
const ADDED: &str = "it stops from the next Run";

/// The type of what a tree holds in a variable that starts as `start`. Only a
/// flag and the two kinds of number can be read: a place, an actor and what is
/// read from the game are none of them.
pub(super) const fn held_type(start: &TreeValue) -> DataType {
    match start {
        TreeValue::Flag(_) => DataType::Boolean,
        TreeValue::Whole(_) => DataType::Integer,
        TreeValue::Number(_) => DataType::Float,
        TreeValue::Place
        | TreeValue::Actor
        | TreeValue::Attribute(_)
        | TreeValue::Ratio(..)
        | TreeValue::Items(_)
        | TreeValue::Ready(_)
        | TreeValue::Distance(_) => DataType::Text,
    }
}

/// What the breakpoint of `state` does.
pub(in crate::studio) fn does_of(state: &TreeState) -> Trigger {
    state
        .trigger
        .as_deref()
        .map_or_else(Trigger::default, Trigger::clone)
}

/// The variables of `tree` a breakpoint can read, each by identity and name.
pub(in crate::studio) fn readable_variables(
    tree: &StateTree,
) -> impl Iterator<Item = (SymbolId, &str)> {
    let held = tree.variables.iter();
    let held = held.filter(|held| can_be_read(held_type(&held.start)));
    held.map(|held| (SymbolId::new(held.id), &*held.name))
}

impl Studio {
    /// The tree and the state at `target`, in an open document.
    pub(in crate::studio) fn state_at(&self, target: Target) -> Option<(&StateTree, &TreeState)> {
        let Target::State {
            document,
            symbol,
            state,
        } = target
        else {
            return None;
        };
        let authoring = self.open_authoring(document)?;
        let tree = authoring.symbols().content(symbol)?.state_tree()?;
        Some((tree, tree.states.get(usize::try_from(state).ok()?)?))
    }

    /// What the node or state of a breakpoint is called.
    pub(in crate::studio) fn point_title(&self, target: Target) -> Option<String> {
        match target {
            Target::State { .. } => self.state_title(target),
            _ => self.node_title(target).map(String::from),
        }
    }

    /// The variable of the tree of a state that `id` names.
    pub(in crate::studio) fn tree_variable(
        &self,
        target: Target,
        id: SymbolId,
    ) -> Option<&TreeVariable> {
        let (tree, _) = self.state_at(target)?;
        tree.variables.iter().find(|held| held.id == id.number())
    }

    /// The state that a line of the running game stands for now: the one of
    /// its name that stops, at its place or else the first.
    pub(in crate::studio::run) fn entered_state(&self, entered: &Entered) -> Option<Target> {
        let authoring = self.open_authoring(entered.document)?;
        let tree = authoring.symbols().content(entered.symbol)?.state_tree()?;
        let stops = |state: &TreeState| {
            let on = state.trigger.as_ref().is_none_or(|held| !held.off);
            state.name == entered.name && state.breakpoint && on
        };
        let place = usize::from(entered.state);
        let found = match tree.states.get(place).filter(|state| stops(state)) {
            Some(_) => place,
            None => tree.states.iter().position(stops)?,
        };
        Some(Target::State {
            document: entered.document,
            symbol: entered.symbol,
            state: u32::try_from(found).ok()?,
        })
    }

    /// Change states of the tree `symbol`, as one step of its history. A change
    /// that changes nothing is no step.
    pub(super) fn alter_states(
        &mut self,
        document: u128,
        symbol: SymbolId,
        change: impl FnOnce(&mut StateTree),
    ) -> Result<(), &'static str> {
        let mut documents = self.workspace.documents().iter();
        let held = documents.find(|held| held.id().number() == document);
        let held = held.ok_or(GONE_STATE)?;
        let key = held.key();
        let content = held.authoring().symbols().content(symbol);
        let content = content.ok_or(GONE_STATE)?;
        let mut what = content.what.clone();
        let Held::StateTree(tree) = &mut what else {
            return Err(GONE_STATE);
        };
        change(tree);
        if what == content.what {
            return Ok(());
        }
        let refactor = Refactor::SetContent {
            id: symbol,
            what: Box::new(what),
        };
        let held = self.workspace.get(key).ok_or(GONE_STATE)?;
        let plan = held.plan(&refactor).map_err(|error| error.message())?;
        let done = self.workspace.commit(key, plan);
        done.map(drop).map_err(|error| error.message())
    }

    /// Whether the running game can stop at the state of `target` and read
    /// what `trigger` asks there.
    pub(super) fn state_standing(&self, target: Target, trigger: &Trigger) -> Standing {
        let (
            Target::State {
                document, symbol, ..
            },
            Some(built),
        ) = (target, &self.run.built)
        else {
            return Standing::Unchecked;
        };
        let Some((_, state)) = self.state_at(target) else {
            return Standing::Unchecked;
        };
        let written = self.run.sites.state_groups(|entered| {
            let tree = entered.document == document && entered.symbol == symbol;
            tree && entered.name == state.name
        });
        if written.is_empty() {
            return match self.run.active() {
                true => Standing::NotBuilt(ADDED),
                false => Standing::Ready,
            };
        }
        let places = written.iter().flat_map(|(_, writings)| writings);
        let mut places = places.peekable();
        let marked = places.peek().is_some();
        let readable = trigger.reads().all(|watched| {
            places.clone().any(|lines| {
                lines.iter().any(|at| {
                    let at = (at.file.as_str(), at.line);
                    found(&self.run.sites, at, target, watched).is_some()
                })
            })
        });
        if readable || !marked {
            Standing::Ready
        } else if self.workspace.unchanged(built) {
            Standing::Invalid(NOT_HELD)
        } else if self.run.active() {
            Standing::NotBuilt(ADDED)
        } else {
            Standing::Unchecked
        }
    }
}
