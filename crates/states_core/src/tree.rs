//! What a compiled tree provides, and the choice it hands back.

use crate::level::Level;
use crate::select::Selection;
use core::fmt::Debug;

/// Which rules are asked first. All the critical rules of the active path are
/// asked before any high one, and those before any normal one.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Priority {
    Critical,
    High,
    Normal,
}

impl Priority {
    pub(crate) const ORDER: [Self; 3] = [Self::Critical, Self::High, Self::Normal];
}

/// A transition a tree chose: where to, and what of the active path stays.
#[derive(Clone, Copy, Debug)]
pub struct Move<S: 'static> {
    /// The new path, root first.
    pub(crate) to: &'static [S],
    /// The level of the state the rule names.
    pub(crate) target: usize,
    /// How many levels stay as they are.
    pub(crate) keep: usize,
    pub(crate) by_event: bool,
}

impl<S> Move<S> {
    /// The waiting event is what chose this: committing it consumes the event.
    #[must_use]
    pub fn by_event(mut self) -> Self {
        self.by_event = true;
        self
    }
}

/// A state tree, as Rust code.
///
/// A rule function answers for the active leaf, so the order among the rules of
/// the leaf and of its ancestors is settled in the code itself: the leaf first,
/// and each level in the order its rules were authored.
pub trait Tree: Sized {
    /// Every state, leaf or group.
    type State: Copy + Eq + Debug + 'static;
    type Event: Copy + Eq + Debug;
    /// Why a task failed.
    type Failure: Copy + Eq + Debug;
    /// Local values and task memory of one instance.
    type Memory;
    /// What conditions read and tasks act on.
    type World<'w>: ?Sized;

    /// Ask of the world what only it can answer mutably, before conditions
    /// read it. It changes nothing.
    fn observe(&self, _world: &mut Self::World<'_>) {}

    /// The path an instance starts on.
    fn start(
        &self,
        select: &mut Selection<'_, Self>,
        world: &Self::World<'_>,
    ) -> Option<Move<Self::State>>;

    /// The first eligible rule of this priority for the active leaf.
    fn transition(
        &self,
        priority: Priority,
        select: &mut Selection<'_, Self>,
        memory: &Self::Memory,
        world: &Self::World<'_>,
    ) -> Option<Move<Self::State>>;

    /// An edge followed at once after a transition. It sees no event and no
    /// outcome of a task, only what its guard reads now.
    fn immediate(
        &self,
        _select: &mut Selection<'_, Self>,
        _memory: &Self::Memory,
        _world: &Self::World<'_>,
    ) -> Option<Move<Self::State>> {
        None
    }

    /// How many task slots `state` holds while it is active.
    fn tasks(&self, _state: Self::State) -> usize {
        0
    }

    fn enter(&self, _state: Self::State, _memory: &mut Self::Memory, _world: &mut Self::World<'_>) {
    }

    fn exit(&self, _state: Self::State, _memory: &mut Self::Memory, _world: &mut Self::World<'_>) {}

    /// Run the tasks of `state`, each through `level`.
    fn tick(
        &self,
        _state: Self::State,
        _level: &mut Level<'_, Self::Failure>,
        _memory: &mut Self::Memory,
        _world: &mut Self::World<'_>,
    ) {
    }
}
