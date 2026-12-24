//! What can be added to a graph: what the editor's Palette holds for it, each
//! with the word `add_node` takes.

use super::super::contract::{object, text};
use super::super::params::Window;
use super::{Found, page};
use crate::studio::node_palette::palette;
use std::collections::BTreeSet;
use visual::authoring::Authoring;
use visual::document::{GraphId, kind_word};

pub(super) fn list(held: &Authoring, graph: GraphId, window: Window) -> Found {
    let symbols = held.symbols();
    let mut listed = BTreeSet::new();
    let offered = palette(held, graph).into_iter();
    let seen =
        offered.filter(|(_, kind)| symbols.visible(*kind, graph).is_ok() && listed.insert(*kind));
    let worded = seen.filter_map(|(title, kind)| {
        let word = kind_word(kind, &symbols.unknown)?;
        Some((word, title, kind.category()))
    });
    let all: Vec<_> = worded.collect();
    page(window, &all, |(word, title, category)| {
        object([
            ("kind", text(word)),
            ("title", text(title)),
            ("category", text(category)),
        ])
    })
}
