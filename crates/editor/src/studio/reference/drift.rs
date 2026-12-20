//! Bringing what the document in front uses of the engine up to date with the
//! engine in use.

use super::Shared;
use crate::studio::navigate::Hit;
use crate::studio::{Message, Studio};
use iced::Task;
use visual::authoring::{Drift, Refactor};

impl Studio {
    /// One step of history: what changed is taken again under its identity,
    /// so its nodes keep their wires. What the engine no longer has is listed.
    pub(super) fn update_members(&mut self) -> Task<Message> {
        let held = self.reference.shared();
        let Some(catalog) = held.as_ref().and_then(Shared::exact) else {
            self.status = "Use Sync Project Catalog first: what the engine offers is not known";
            return Task::none();
        };
        let Some(authoring) = self.authoring() else {
            return Task::none();
        };
        // The classes first: their members are taken into them.
        let mut offers = authoring.restated(catalog);
        let mut gone = Vec::new();
        for (id, drift) in authoring.drifted(catalog) {
            match drift {
                Drift::Changed(offer) => offers.push(*offer),
                Drift::Gone => {
                    let Some((native, member)) = authoring.symbols().native_member(id) else {
                        continue;
                    };
                    let label = [&*native.name, ".", &*member.name, " is not in this engine"];
                    gone.push(Hit {
                        label: label.concat(),
                        place: None,
                    });
                }
            }
        }
        if offers.is_empty() && gone.is_empty() {
            self.status = "The document uses the engine as it is";
            return Task::none();
        }
        if !offers.is_empty() {
            let refactor = Refactor::UpdateNatives(offers);
            self.refactor(&refactor, "Engine members updated · look at their pins");
        }
        if gone.is_empty() {
            return Task::none();
        }
        self.show_rows(String::from("Members the engine does not have"), gone)
    }
}
