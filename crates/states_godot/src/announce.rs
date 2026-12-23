//! What the node says after the tree moved: the tasks handed to other systems,
//! the signals, and what arrived while the tree was lent out.

use crate::fail;
use crate::runner::StateTreeRunner;
use godot::prelude::*;
use states_core::{EventId, Finished, MAX_TASKS, Report, StateId, TreeCode};

impl StateTreeRunner {
    /// Give the tree what arrived while it was lent out.
    fn hand_over(&mut self) {
        if let Some(run) = self.run.as_mut() {
            for event in self.posted.drain(..) {
                if run.post(event).is_err() {
                    fail("STATES: the event queue is full.");
                }
            }
            for (task, succeeded) in self.answered.drain(..) {
                run.memory_mut().complete(task, succeeded);
            }
        }
        if std::mem::take(&mut self.stopping) {
            self.stop();
        }
    }

    pub(crate) fn announce(
        &mut self,
        before: Option<StateId>,
        report: Option<Report<EventId, states_core::Failed>>,
    ) {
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
            self.signals().state_changed().emit(&name);
        }
        let code = self.code;
        for (_, _, task) in news.into_iter().flatten() {
            let names = code.map(TreeCode::task_names);
            let name = task.and_then(|task| names?.get(usize::from(task)));
            if let Some(name) = name {
                self.signals().task_started().emit(&GString::from(*name));
            }
        }
        if let Some(report) = report {
            self.said(report);
        }
        self.say_ended();
        self.say_answered();
        self.hand_over();
    }

    /// Say how what the tree did itself went.
    pub(crate) fn say_ended(&mut self) {
        let mut ended = std::mem::take(&mut self.ended);
        for (state, ok) in ended.drain(..) {
            let name = self.name_of(Some(state));
            self.signals().task_ended().emit(&name, ok);
        }
        // Keep the room for the next ones.
        if self.ended.is_empty() {
            self.ended = ended;
        }
    }

    /// What a tick found: an event nobody took, or the end of the tree.
    fn said(&mut self, report: Report<EventId, states_core::Failed>) {
        if let Some(event) = report.unhandled {
            let name = self
                .code
                .and_then(|code| code.event_names().get(usize::from(event.0)));
            if let Some(name) = name {
                self.signals().event_unhandled().emit(&GString::from(*name));
            }
        }
        if let Some(finished) = report.finished {
            let succeeded = finished == Finished::Succeeded;
            self.signals().finished().emit(succeeded);
        }
    }
}
