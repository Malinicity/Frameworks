//! The engine probe of the query service on its own, so that what its calls
//! cost can be measured from outside. Nothing of a game uses it.

use crate::probe::{Asking, Place, Stage};
use godot::classes::Node;
use godot::prelude::*;
use states_core::query::Probe;

/// The askers one probe serves, each by its owner and query.
pub struct Probing {
    asking: Asking,
    places: Vec<(u64, &'static str, Place)>,
}

impl Probing {
    #[must_use]
    pub fn new() -> Self {
        Self {
            asking: Asking::new(),
            places: Vec::new(),
        }
    }

    /// Let `owner` ask `query` from `actor`, about the nodes of `group`.
    pub fn place(
        &mut self,
        owner: u64,
        query: &'static str,
        actor: Gd<Node>,
        group: &str,
        volume: bool,
    ) {
        let place = Place {
            actor,
            group: StringName::from(group),
            volume,
        };
        self.places.push((owner, query, place));
    }

    /// Probe the engine as a step of the service does. Only on a physics frame.
    pub fn probe<R>(&mut self, work: impl FnOnce(&mut dyn Probe) -> R) -> R {
        let mut stage = Stage::new(&mut self.asking, &self.places);
        work(&mut stage)
    }
}

impl Default for Probing {
    fn default() -> Self {
        Self::new()
    }
}
