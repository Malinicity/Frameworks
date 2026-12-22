//! Scopes held on a GAS entity: counted tags and effects that only grant them.

use crate::MAX_DEPTH;
use crate::scope::{Scope, ScopeError};
use crate::tree::Tree;
use gas_core::identity::EntityId;
use gas_core::world::{ScopeChange, ScopeHold, ScopeRefusal, ScopeSet, World};

/// The world a tree with scopes runs against.
pub trait GasWorld {
    /// The game's GAS world and the entity this instance acts for, when it
    /// acts for one.
    fn gas(&mut self) -> Option<(&mut World, EntityId)>;
}

/// A tree whose states hold tags and effects while they are active.
pub trait GasTree: Tree {
    fn scope(&self, state: Self::State) -> Option<&ScopeSet>;
}

/// The receipts of the active levels, one a level.
#[derive(Debug, Default)]
pub struct GasScope {
    holds: [ScopeHold; MAX_DEPTH],
}

impl<T: GasTree> Scope<T> for GasScope
where
    for<'w> T::World<'w>: GasWorld,
{
    type Change = Option<ScopeChange>;

    fn exchange(
        &mut self,
        tree: &T,
        keep: usize,
        entering: &[T::State],
        world: &mut T::World<'_>,
    ) -> Result<Self::Change, ScopeError> {
        let mut sets: [Option<&ScopeSet>; MAX_DEPTH] = [None; MAX_DEPTH];
        for (set, state) in sets.iter_mut().zip(entering) {
            *set = tree.scope(*state);
        }
        let sets = sets.get(..entering.len()).ok_or(ScopeError::Full)?;
        let holds = self.holds.get_mut(keep..).ok_or(ScopeError::Full)?;
        if sets.iter().all(Option::is_none) && holds.iter().all(ScopeHold::is_empty) {
            return Ok(None);
        }
        let (gas, owner) = world.gas().ok_or(ScopeError::Gone)?;
        let change = gas.stage_scope(owner, holds, sets).map_err(refused)?;
        Ok(Some(change))
    }

    fn publish(&mut self, change: Self::Change, world: &mut T::World<'_>) {
        // A change was staged on a world that was there.
        if let (Some(change), Some((gas, _))) = (change, world.gas()) {
            gas.publish_scope(change);
        }
    }
}

fn refused(refusal: ScopeRefusal) -> ScopeError {
    match refusal {
        ScopeRefusal::Gone => ScopeError::Gone,
        ScopeRefusal::Foreign => ScopeError::Foreign,
        ScopeRefusal::Unsupported => ScopeError::Unsupported,
        ScopeRefusal::Full => ScopeError::Full,
        ScopeRefusal::Immune => ScopeError::Immune,
    }
}
