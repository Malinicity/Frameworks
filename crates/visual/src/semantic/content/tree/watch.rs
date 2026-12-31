//! A query task that asks again while its state is active and keeps what each
//! look saw in variables of the tree, and what only a tree that does so, or
//! that compares two variables, says.

use super::{Amount, StateTree, TreeState, TreeTask, TreeValue};
use crate::graph::{Float, SymbolId};

const GONE: &str = "That part of the state is gone";
const NOT_SECONDS: &str = "Write seconds above zero, or a table cell, as @Table.Row.column";

/// The task runs as long as its state and never ends by itself.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Watch {
    /// None chosen yet.
    pub query: Option<SymbolId>,
    /// The place variable the best place is written into, only when one is
    /// found.
    pub into: Option<u16>,
    /// Seconds between two looks: a number or a table cell.
    pub every: Amount,
    /// A flag: whether the last look found a place.
    pub seen: Option<u16>,
    /// A number: how far that place is, very large when none was found.
    pub distance: Option<u16>,
    /// A number: seconds since a look last found one, very large before the
    /// first one does.
    pub unseen: Option<u16>,
}

/// One of the variables a watch keeps what it saw in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WatchPart {
    Into,
    Seen,
    Distance,
    Unseen,
}

impl WatchPart {
    pub const ALL: [Self; 4] = [Self::Into, Self::Seen, Self::Distance, Self::Unseen];

    /// Whether a variable of this kind can keep it.
    #[must_use]
    pub const fn takes(self, value: &TreeValue) -> bool {
        match self {
            Self::Into => matches!(value, TreeValue::Place | TreeValue::Actor),
            Self::Seen => matches!(value, TreeValue::Flag(_)),
            Self::Distance | Self::Unseen => matches!(value, TreeValue::Number(_)),
        }
    }
}

impl Watch {
    pub const fn held(&self, part: WatchPart) -> Option<u16> {
        match part {
            WatchPart::Into => self.into,
            WatchPart::Seen => self.seen,
            WatchPart::Distance => self.distance,
            WatchPart::Unseen => self.unseen,
        }
    }

    pub const fn held_mut(&mut self, part: WatchPart) -> &mut Option<u16> {
        match part {
            WatchPart::Into => &mut self.into,
            WatchPart::Seen => &mut self.seen,
            WatchPart::Distance => &mut self.distance,
            WatchPart::Unseen => &mut self.unseen,
        }
    }

    /// Every variable it names, with what it keeps there.
    pub fn kept(&self) -> impl Iterator<Item = (WatchPart, u16)> + '_ {
        let parts = WatchPart::ALL.into_iter();
        parts.filter_map(|part| Some((part, self.held(part)?)))
    }

    /// Whether the time between looks is one it can have.
    pub(super) fn timed(&self) -> bool {
        match &self.every {
            Amount::Fixed(seconds) => seconds.get() > 0.0,
            Amount::Cell(_) => true,
            Amount::Variable(_) => false,
        }
    }
}

impl StateTree {
    /// Whether it says what only schema 24 can hold.
    #[must_use]
    pub fn senses(&self) -> bool {
        let varied = |amount: &Amount| matches!(amount, Amount::Variable(_));
        self.states.iter().any(|state| {
            let watches = state.tasks.iter();
            let mut watches = watches.filter(|task| matches!(task, TreeTask::Watch(_)));
            watches.next().is_some() || state.compares.iter().any(|held| varied(&held.value))
        })
    }
}

impl TreeState {
    /// Make the query task at `at` ask again every second, or only once.
    pub fn pick_watching(&mut self, at: usize, again: bool) -> Result<(), &'static str> {
        let task = self.tasks.get_mut(at).ok_or(GONE)?;
        *task = match (&*task, again) {
            (&TreeTask::Query(query, into), true) => TreeTask::Watch(Watch {
                query,
                into,
                every: Amount::Fixed(Float::new(1.0).ok_or(NOT_SECONDS)?),
                seen: None,
                distance: None,
                unseen: None,
            }),
            (TreeTask::Watch(watch), false) => TreeTask::Query(watch.query, watch.into),
            _ => return Err(GONE),
        };
        Ok(())
    }

    /// Keep `part` of what the watch at `at` sees in `variable`, or nowhere.
    pub fn pick_watched(
        &mut self,
        at: usize,
        part: WatchPart,
        variable: Option<u16>,
    ) -> Result<(), &'static str> {
        match self.tasks.get_mut(at) {
            Some(TreeTask::Watch(watch)) => {
                *watch.held_mut(part) = variable;
                Ok(())
            }
            _ => Err(GONE),
        }
    }

    pub(super) fn every_shown(&self, at: usize) -> String {
        match self.tasks.get(at) {
            Some(TreeTask::Watch(watch)) => watch.every.shown(),
            _ => String::new(),
        }
    }

    pub(super) fn type_every(&mut self, at: usize, text: &str) -> Result<(), &'static str> {
        let Some(TreeTask::Watch(watch)) = self.tasks.get_mut(at) else {
            return Err(GONE);
        };
        let every = Amount::of(text).ok_or(NOT_SECONDS)?;
        let was = std::mem::replace(&mut watch.every, every);
        if !watch.timed() {
            watch.every = was;
            return Err(NOT_SECONDS);
        }
        Ok(())
    }
}
