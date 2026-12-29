//! The signals of the runner: what the dialogue asks next and that it is over.

use super::DialogueRunner;
use crate::content::whole;
use dialogue_core::{Flow, Prompt, Session};
use gas_godot::Tell;
use godot::prelude::*;

gas_godot::signal_names! {
    pub(super) struct Signals {
        line_shown,
        choices_shown,
        wait_started,
        event_awaited,
        input_requested,
        dialogue_ended,
        action_refused,
    }
}

impl DialogueRunner {
    pub(super) fn show(&mut self, flow: Flow) {
        match flow {
            Flow::Ended => {
                self.tell_end();
            }
            Flow::Suspended(prompt) => match prompt {
                // The words are made for whoever hears them, and not at all for nobody.
                Prompt::Line { speaker, text, .. } => {
                    self.tell(self.signals_named.line_shown.clone(), |this| {
                        [
                            i64::from(speaker.0).to_variant(),
                            this.text_of(text).to_variant(),
                        ]
                    });
                }
                Prompt::Choices(set) => {
                    self.tell(self.signals_named.choices_shown.clone(), |_| {
                        [whole(set.visible().count()).to_variant()]
                    });
                }
                Prompt::Wait(seconds) => {
                    self.tell(self.signals_named.wait_started.clone(), |_| {
                        [f64::from(seconds).to_variant()]
                    });
                }
                Prompt::WaitEvent(key) => {
                    self.tell(self.signals_named.event_awaited.clone(), |_| {
                        [i64::from(key).to_variant()]
                    });
                }
                Prompt::Input(_) => {
                    self.tell(self.signals_named.input_requested.clone(), |_| []);
                }
            },
        }
    }

    /// Says a conversation is over, keeping which one for whoever hears it.
    pub(super) fn tell_end(&mut self) {
        self.told = self.session.as_ref().map(Session::root);
        self.tell(self.signals_named.dialogue_ended.clone(), |_| []);
    }
}
