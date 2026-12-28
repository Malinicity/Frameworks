//! What the signals of the runner are called and the texts they hand over, made once: the
//! names of the signals with the node, those of a tree when it is bound.

use crate::runner::StateTreeRunner;
use godot::prelude::*;
use states_core::{StateId, TreeCode};

gas_godot::signal_names! {
    pub(crate) struct Signals {
        state_changed,
        task_started,
        finished,
        failed,
        event_unhandled,
        event_cancelled,
        release_refused,
        task_ended,
        query_answered,
    }
}

/// The names a bound tree has for its states, tasks and events, as the engine holds them.
#[derive(Default)]
pub(crate) struct Texts {
    states: Vec<GString>,
    tasks: Vec<GString>,
    events: Vec<GString>,
}

impl Texts {
    pub(crate) fn of(code: &'static dyn TreeCode) -> Self {
        let made = |names: &[&str]| names.iter().map(|name| GString::from(*name)).collect();
        Self {
            states: made(code.state_names()),
            tasks: made(code.task_names()),
            events: made(code.event_names()),
        }
    }

    pub(crate) fn task(&self, task: u16) -> Option<GString> {
        self.tasks.get(usize::from(task)).cloned()
    }

    pub(crate) fn event(&self, event: u16) -> Option<GString> {
        self.events.get(usize::from(event)).cloned()
    }
}

impl StateTreeRunner {
    /// The name of `state`, empty for none.
    pub(crate) fn name_of(&self, state: Option<StateId>) -> GString {
        let found = state.and_then(|state| self.texts.states.get(usize::from(state.0)));
        found.map_or_else(GString::new, GString::clone)
    }
}
