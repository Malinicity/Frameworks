//! What the node says after the tree moved: the tasks handed to other systems,
//! the signals, and what arrived while the tree was lent out.

use crate::fail;
use crate::runner::StateTreeRunner;
use gas_godot::freeing::telling;
use godot::prelude::*;
use states_core::{EventId, Finished, MAX_TASKS, PostError, Report, StateId, TreeCode};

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
            for (task, succeeded) in self.answered.drain(..) {
                run.memory_mut().complete(task, succeeded);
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
        let after = self.leaf();
        if after.is_some() && after != before {
            let name = self.name_of(after);
            telling(|| self.signals().state_changed().emit(&name));
        }
        let code = self.code;
        for (_, _, task) in news.into_iter().flatten() {
            // A listener stopped or replaced the run these were collected for.
            if self.turn != turn {
                break;
            }
            let names = code.map(TreeCode::task_names);
            let name = task.and_then(|task| names?.get(usize::from(task)));
            if let Some(name) = name {
                telling(|| self.signals().task_started().emit(&GString::from(*name)));
            }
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
            let name = self.name_of(Some(state));
            telling(|| self.signals().task_ended().emit(&name, ok));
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
        if let Some(event) = report.unhandled {
            let name = self
                .code
                .and_then(|code| code.event_names().get(usize::from(event.0)));
            if let Some(name) = name {
                telling(|| self.signals().event_unhandled().emit(&GString::from(*name)));
            }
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
            let state = self.name_of(Some(cause.state));
            let task = i64::from(cause.task);
            telling(|| self.signals().failed().emit(&state, task));
        }
        if self.turn == turn {
            let succeeded = finished == Finished::Succeeded;
            telling(|| self.signals().finished().emit(succeeded));
        }
    }
}
