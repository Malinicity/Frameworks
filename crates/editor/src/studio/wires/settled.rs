//! Menus whose choices are known when they open.

use super::{Choice, Offer, Place, Rewire};
use crate::studio::GraphTab;
use visual::graph::{Kind, Revision};

impl Choice {
    /// One node to place, joined to nothing.
    pub(in crate::studio) fn of(label: String, kind: Kind) -> Self {
        Self {
            label,
            note: String::new(),
            kind: Some(kind),
            rewire: Rewire::default(),
            pick: None,
        }
    }
}

impl Offer {
    /// A menu whose choices are all known when it opens.
    pub(in crate::studio) fn settled(
        tab: GraphTab,
        revision: Revision,
        place: Place,
        title: &'static str,
        choices: Vec<Choice>,
    ) -> Self {
        Self {
            tab,
            revision,
            place,
            title,
            search: String::new(),
            wire: None,
            kinds: Vec::new(),
            links: Vec::new(),
            choices,
        }
    }
}
