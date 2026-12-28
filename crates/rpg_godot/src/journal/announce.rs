//! The signals of the journal: what happened in the log, told to whoever is connected.

use super::{QuestJournal, number};
use crate::content::{Content, current};
use gas_godot::Tell;
use godot::prelude::*;
use quest_core::{Notice, QuestId};

gas_godot::signal_names! {
    pub(super) struct Signals {
        quest_state_changed,
        objective_progressed,
        objective_completed,
        quest_ready,
        reward_events_lost,
    }
}

/// What telling takes, made once: the name of each quest as the engine holds it, and the room
/// the notices of the log are taken into.
#[derive(Default)]
pub(super) struct Said {
    quests: Vec<(QuestId, StringName)>,
    notices: Vec<Notice>,
}

impl Said {
    pub(super) fn of(content: &Content) -> Self {
        let quests = content.quests.iter();
        Self {
            quests: quests
                .map(|(name, id)| (*id, StringName::from(*name)))
                .collect(),
            notices: Vec::new(),
        }
    }

    fn quest(&self, id: QuestId) -> StringName {
        let found = self.quests.iter().find(|held| held.0 == id);
        found.map_or_else(StringName::default, |held| held.1.clone())
    }
}

impl QuestJournal {
    /// Tells listeners what happened in the log since last asked.
    pub(crate) fn announce(&mut self) {
        let (Some(log), Some(_)) = (self.log.clone(), current(&self.content)) else {
            return;
        };
        // A listener that writes to the journal is told from a room of its own.
        let mut notices = std::mem::take(&mut self.said.notices);
        log.borrow_mut().take_notices(&mut notices);
        for notice in notices.drain(..) {
            self.say_notice(notice);
        }
        if self.said.notices.is_empty() {
            self.said.notices = notices;
        }
    }

    fn say_notice(&mut self, notice: Notice) {
        match notice {
            Notice::State(id, state) => {
                self.tell(self.signals_named.quest_state_changed.clone(), |this| {
                    [this.said.quest(id).to_variant(), number(state).to_variant()]
                });
            }
            Notice::Progress(id, objective, count) => {
                self.tell(self.signals_named.objective_progressed.clone(), |this| {
                    [
                        this.said.quest(id).to_variant(),
                        i64::from(objective.0).to_variant(),
                        i64::from(count).to_variant(),
                    ]
                });
            }
            Notice::ObjectiveDone(id, objective) => {
                self.tell(self.signals_named.objective_completed.clone(), |this| {
                    [
                        this.said.quest(id).to_variant(),
                        i64::from(objective.0).to_variant(),
                    ]
                });
            }
            Notice::Ready(id) => {
                self.tell(self.signals_named.quest_ready.clone(), |this| {
                    [this.said.quest(id).to_variant()]
                });
            }
        }
    }
}
