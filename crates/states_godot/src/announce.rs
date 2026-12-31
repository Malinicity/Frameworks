//! What the node says after the tree moved: the tasks handed to other systems,
//! the signals, and what arrived while the tree was lent out.

use crate::fail;
use crate::runner::StateTreeRunner;
use crate::tasks::{Answered, wait_of};
use gas_godot::Tell;
use godot::prelude::*;
use states_core::{EventId, Finished, MAX_TASKS, PostError, Report, StateId};

impl StateTreeRunner {
    /// Give the tree what arrived while it was lent out.
    fn hand_over(&mut self) {
        let mut late = Vec::new();
        if let Some(run) = self.run.as_mut() {
            for event in self.posted.drain(..) {
                match run.post(event) {
                    Ok(()) => {}
                    // The tree ended meanwhile: nothing will examine it.
                    Err(PostError::Stopped(event)) => late.push(event),
                    Err(PostError::Full(_)) => fail("STATES: the event queue is full."),
                }
            }
            for (answered, succeeded) in self.answered.drain(..) {
                let memory = run.memory_mut();
                match answered {
                    Answered::Name(task) => memory.complete(task, succeeded),
                    // One of a run a restore replaced meanwhile answers nothing.
                    Answered::Wait(task) => wait_of(self.turn, task)
                        .is_some_and(|wait| memory.complete_wait(wait, succeeded)),
                };
            }
        }
        self.say_cancelled(late);
        if std::mem::take(&mut self.stopping) {
            self.stop();
        }
    }

    pub(crate) fn announce(
        &mut self,
        before: Option<StateId>,
        report: Option<Report<EventId, states_core::Failed>>,
    ) {
        // A listener may stop or replace the run while it is being told.
        let turn = self.turn;
        self.cancel_left();
        self.cancel_casts_left();
        self.cancel_seeks_left();
        let mut news = [None; MAX_TASKS];
        if let Some(run) = self.run.as_mut() {
            for (slot, held) in news.iter_mut().zip(run.memory_mut().news()) {
                *slot = Some(held);
            }
        }
        self.lent = true;
        for (state, task, name) in news.into_iter().flatten() {
            if name.is_none() {
                self.duty(state, task);
            }
        }
        self.lent = false;
        // Named before anybody hears, as a listener may bind another tree.
        let started = news.map(|held| {
            let (state, task, name) = held?;
            let name = name?;
            Some((self.texts.task(name)?, self.told_of(name, state, task)))
        });
        let after = self.leaf();
        if after.is_some() && after != before {
            self.tell(self.signals_named.state_changed.clone(), |this| {
                [this.name_of(after).to_variant()]
            });
        }
        for (name, told) in started.into_iter().flatten() {
            // A listener stopped or replaced the run these were collected for.
            if self.turn != turn {
                break;
            }
            // A listener may move the tree, which tells of others meanwhile.
            let outer = std::mem::replace(&mut self.announced, told);
            self.tell(self.signals_named.task_started.clone(), |_| {
                [name.to_variant()]
            });
            self.announced = outer;
        }
        if let Some(report) = report
            && self.turn == turn
        {
            self.said(report);
        }
        self.say_ended();
        self.say_answered();
        self.hand_over();
    }

    /// Say how the tasks that ended went.
    pub(crate) fn say_ended(&mut self) {
        let turn = self.turn;
        let mut ended = std::mem::take(&mut self.ended);
        for (state, ok) in ended.drain(..) {
            // A listener stopped or replaced the run the rest belong to.
            if self.turn != turn {
                break;
            }
            self.tell(self.signals_named.task_ended.clone(), |this| {
                [this.name_of(Some(state)).to_variant(), ok.to_variant()]
            });
        }
        // Keep the room for the next ones.
        if self.ended.is_empty() {
            self.ended = ended;
        }
    }

    /// What a tick found: an event nobody took, or the end of the tree.
    fn said(&mut self, report: Report<EventId, states_core::Failed>) {
        // Taken before any listener may start another run. Of a run one has
        // stopped or replaced, only its unexamined events are still told.
        let turn = self.turn;
        let finished = report.finished;
        let left = finished.and_then(|_| self.run.as_mut().map(|run| run.cancel_events()));
        if let Some(event) = report.unhandled
            && let Some(name) = self.texts.event(event.0)
        {
            self.tell(self.signals_named.event_unhandled.clone(), |_| {
                [name.to_variant()]
            });
        }
        let Some(finished) = finished else {
            return;
        };
        if let Some(why) = report.kept
            && self.turn == turn
        {
            self.say_release_refused(why);
        }
        self.say_cancelled(left.into_iter().flatten());
        if let Finished::Failed(cause) = finished
            && self.turn == turn
        {
            self.tell(self.signals_named.failed.clone(), |this| {
                [
                    this.name_of(Some(cause.state)).to_variant(),
                    i64::from(cause.task).to_variant(),
                ]
            });
        }
        if self.turn == turn {
            let succeeded = finished == Finished::Succeeded;
            self.tell(self.signals_named.finished.clone(), |_| {
                [succeeded.to_variant()]
            });
        }
    }
}
