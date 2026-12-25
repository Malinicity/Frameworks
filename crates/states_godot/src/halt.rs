//! Stopping a tree: the events it tells cancelled, and what it could not give
//! up and keeps for its next start.

use crate::fail;
use crate::runner::StateTreeRunner;
use gas_godot::freeing::telling;
use gas_godot::with_world_or_later;
use godot::prelude::*;
use states_core::{Actor, CompiledTree, EventId, ScopeError, TreeCode};
use std::rc::Rc;

/// A stopped run whose release was refused, with the receipts it still has.
pub(crate) struct Kept {
    pub(crate) run: CompiledTree,
    /// Why, until it has been said.
    why: Option<ScopeError>,
}

impl StateTreeRunner {
    pub(crate) fn say_cancelled(&mut self, events: impl IntoIterator<Item = EventId>) {
        for event in events {
            let names = self.code.map(TreeCode::event_names);
            let name = names.and_then(|names| names.get(usize::from(event.0)));
            if let Some(name) = name {
                telling(|| self.signals().event_cancelled().emit(&GString::from(*name)));
            }
        }
    }

    pub(crate) fn say_release_refused(&mut self, why: ScopeError) {
        fail("STATES: what a state holds could not be given up; it is kept.");
        let why = GString::from(&why.to_string());
        telling(|| self.signals().release_refused().emit(&why));
    }

    /// Say a release that was refused, once.
    pub(crate) fn say_kept(&mut self) {
        let why = self
            .kept
            .borrow_mut()
            .as_mut()
            .and_then(|held| held.why.take());
        if let Some(why) = why {
            self.say_release_refused(why);
        }
    }

    /// Keep a run that did not start or restore, with what it holds.
    pub(crate) fn keep_run(&mut self, run: CompiledTree) {
        *self.kept.borrow_mut() = Some(Kept { run, why: None });
    }
}

#[godot_api(secondary)]
impl StateTreeRunner {
    /// Leave every state and give up what they hold. Events not examined are
    /// told by `event_cancelled`. What cannot be given up is told by
    /// `release_refused` and kept.
    #[func]
    pub fn stop(&mut self) {
        if self.lent {
            self.stopping = true;
            return;
        }
        let posted = self.posted.split_off(0);
        self.answered.clear();
        self.ended.clear();
        let Some(mut run) = self.run.take() else {
            self.say_cancelled(posted);
            return;
        };
        self.turn = self.turn.wrapping_add(1);
        self.cancel_left();
        self.hide_queries();
        self.drop_seeks();
        let events = run.cancel_events();
        let owner = self.owner;
        let kept = Rc::clone(&self.kept);
        {
            let _guard = self.base_mut();
            with_world_or_later(move |world| {
                let stopped = run.stop(&mut Actor {
                    gas: world,
                    owner,
                    holdings: None,
                    observed: Default::default(),
                });
                if let Some(why) = stopped.kept {
                    *kept.borrow_mut() = Some(Kept {
                        run,
                        why: Some(why),
                    });
                }
            });
        }
        self.say_cancelled(events.chain(posted));
        self.say_kept();
    }
}
