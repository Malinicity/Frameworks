//! The abilities a running tree waits on: one run for each task that aimed
//! one, heard ending through the world that runs it.

use super::StateId;
use crate::MAX_TASKS;
use gas_core::identity::{AbilityHandle, ActivationId, EntityId};
use gas_core::world::{CancelReason, Listener, ListenerId, Notice, World};
use std::cell::Cell;
use std::rc::Rc;

/// Which wait of the board a cast answers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CastAt {
    /// The number of the wait, as `Board::duty_wait` gives it.
    pub wait: u32,
    pub state: StateId,
    pub task: u8,
}

/// Runs to cancel, as their waits were left.
pub type Runs = [Option<(AbilityHandle, ActivationId)>; MAX_TASKS];

#[derive(Clone, Copy, Debug)]
struct Cast {
    at: CastAt,
    handle: AbilityHandle,
    /// None after a restore, until the run that came back is found.
    run: Option<ActivationId>,
    /// Whether the run ended normally, once it has ended.
    ended: Option<bool>,
}

/// The casts of one runner. The host listens with it to the entity it acts for
/// and takes, before each tick, the ones that ended.
#[derive(Default)]
pub struct Casts {
    held: [Cell<Option<Cast>>; MAX_TASKS],
    /// The grant being activated, and the newest of its runs to end meanwhile
    /// with whether it ended normally.
    starting: Cell<Option<AbilityHandle>>,
    early: Cell<Option<(ActivationId, bool)>>,
    heard: Cell<Option<(EntityId, ListenerId)>>,
}

impl Casts {
    /// Hear the ends of the runs of `owner` until `detach`. False when it is
    /// gone.
    pub fn attach(self: &Rc<Self>, world: &mut World, owner: EntityId) -> bool {
        if self.heard.get().is_some_and(|(held, _)| held == owner) {
            return true;
        }
        self.detach(world);
        let listener = Rc::clone(self);
        let listening = world.listen(owner, listener);
        self.heard.set(listening.map(|id| (owner, id)));
        listening.is_some()
    }

    pub fn detach(&self, world: &mut World) {
        if let Some((entity, listener)) = self.heard.take() {
            world.unlisten(entity, listener);
        }
    }

    /// Activate the grant `handle` through `activate` and wait at `at` for the
    /// run it starts. `Some(succeeded)` when there is nothing to wait for: it
    /// was refused, or the run is over already.
    pub fn begin(
        &self,
        world: &mut World,
        at: CastAt,
        handle: AbilityHandle,
        activate: impl FnOnce(&mut World) -> Option<ActivationId>,
    ) -> Option<bool> {
        self.starting.set(Some(handle));
        self.early.set(None);
        let started = activate(world);
        self.starting.set(None);
        let Some(run) = started else {
            return Some(false);
        };
        if !world.is_activation_current(handle, run) {
            return Some(self.early.get() == Some((run, true)));
        }
        let cast = Cast {
            at,
            handle,
            run: Some(run),
            ended: None,
        };
        // A board holds no more waits than there is room for here.
        (!self.keep(cast)).then_some(false)
    }

    fn keep(&self, cast: Cast) -> bool {
        let free = self.held.iter().find(|slot| slot.get().is_none());
        free.map(|slot| slot.set(Some(cast))).is_some()
    }

    /// Whether none is waited for.
    pub fn is_empty(&self) -> bool {
        self.held.iter().all(|slot| slot.get().is_none())
    }

    /// Whether one has ended and is still to be taken: a save made now would
    /// lose how.
    pub fn owed(&self) -> bool {
        let mut held = self.held.iter().filter_map(Cell::get);
        held.any(|cast| cast.ended.is_some())
    }

    /// Find the runs a restore brought back: the newest of the grant. A wait
    /// with none has failed.
    pub fn adopt(&self, world: &World) {
        for slot in &self.held {
            let unfound = slot
                .get()
                .filter(|cast| cast.run.is_none() && cast.ended.is_none());
            if let Some(mut cast) = unfound {
                let runs = world.activation_scopes(cast.handle);
                cast.run = runs.map(|row| row.activation).max();
                cast.ended = cast.run.is_none().then_some(false);
                slot.set(Some(cast));
            }
        }
    }

    /// Take the waits whose run ended: which, and whether it ended normally.
    pub fn ended(&self) -> impl Iterator<Item = (CastAt, bool)> + '_ {
        self.held.iter().filter_map(|slot| {
            let cast = slot.get()?;
            let succeeded = cast.ended?;
            slot.set(None);
            Some((cast.at, succeeded))
        })
    }

    /// Forget the waits that `open` no longer has, and give the runs they
    /// leave going.
    pub fn leave(&self, open: impl Fn(CastAt) -> bool) -> Runs {
        let mut left: Runs = [None; MAX_TASKS];
        for (slot, out) in self.held.iter().zip(&mut left) {
            if let Some(cast) = slot.get().filter(|cast| !open(cast.at)) {
                slot.set(None);
                let going = cast.run.filter(|_| cast.ended.is_none());
                *out = going.map(|run| (cast.handle, run));
            }
        }
        left
    }

    /// A restore replaced the run of the tree: wait for `owed` instead, which
    /// `adopt` finds the runs of. Gives the runs of the replaced waits that
    /// nothing waits for now.
    pub fn restored(&self, owed: impl Iterator<Item = (CastAt, AbilityHandle)>) -> Runs {
        let replaced = self.held.each_ref().map(Cell::take);
        for (at, handle) in owed {
            self.keep(Cast {
                at,
                handle,
                run: None,
                ended: None,
            });
        }
        replaced.map(|held| {
            let cast = held.filter(|cast| cast.ended.is_none())?;
            let mut waited = self.held.iter().filter_map(Cell::get);
            if waited.any(|kept| kept.handle == cast.handle) {
                return None;
            }
            cast.run.map(|run| (cast.handle, run))
        })
    }
}

impl Listener for Casts {
    fn notify(&self, _: &mut World, _: EntityId, notice: &Notice) {
        let Notice::AbilityEnded {
            handle,
            activation,
            cancelled,
            reason,
        } = *notice
        else {
            return;
        };
        let succeeded = !cancelled;
        let newest = self.early.get().is_none_or(|(run, _)| run < activation);
        if self.starting.get() == Some(handle) && newest {
            self.early.set(Some((activation, succeeded)));
        }
        for slot in &self.held {
            // One a restore still looks for is the run that came back, which a
            // reset under way is not ending.
            let mine = slot.get().filter(|cast| {
                cast.handle == handle
                    && cast
                        .run
                        .map_or(reason != CancelReason::Cleanup, |run| run == activation)
            });
            if let Some(mut cast) = mine {
                cast.ended = Some(succeeded);
                slot.set(Some(cast));
            }
        }
    }
}
