//! Nodes and pins of a kind this version does not know, kept as their
//! document states them.
//!
//! Nothing here is interpreted. A record is written back as it was read, so
//! opening and saving a document loses nothing a later version put in it.

use crate::document::DocumentData;
use crate::graph::{Kind, Pin, SymbolId};
use std::collections::BTreeMap;

/// Bytes one such node may take, with the words of its pins.
pub const MAX_UNKNOWN: usize = 4096;

/// What the document says of each, found by position. Equal records are one.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Unknown {
    nodes: Vec<Box<str>>,
    pins: Vec<Box<str>>,
}

fn held(list: &[Box<str>], id: SymbolId) -> Option<&str> {
    let place = usize::try_from(id.number()).ok()?;
    Some(list.get(place)?)
}

impl Unknown {
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.pins.is_empty()
    }

    /// Everything the record of a node says after its identity.
    pub fn node(&self, id: SymbolId) -> Option<&str> {
        held(&self.nodes, id)
    }

    /// The kind of a node, as its document calls it.
    pub fn word(&self, id: SymbolId) -> Option<&str> {
        self.node(id)?.split_ascii_whitespace().next()
    }

    pub fn pin(&self, id: SymbolId) -> Option<&str> {
        held(&self.pins, id)
    }
}

/// Collects records, each once.
#[derive(Default)]
pub struct Keeper {
    nodes: BTreeMap<Box<str>, SymbolId>,
    pins: BTreeMap<Box<str>, SymbolId>,
    held: Unknown,
}

fn keep(
    known: &mut BTreeMap<Box<str>, SymbolId>,
    list: &mut Vec<Box<str>>,
    text: &str,
) -> Option<SymbolId> {
    if let Some(id) = known.get(text) {
        return Some(*id);
    }
    let id = SymbolId::new(u32::try_from(list.len()).ok()?);
    list.push(text.into());
    known.insert(text.into(), id);
    Some(id)
}

impl Keeper {
    pub fn node(&mut self, text: &str) -> Option<SymbolId> {
        keep(&mut self.nodes, &mut self.held.nodes, text)
    }

    pub fn pin(&mut self, word: &str) -> Option<SymbolId> {
        keep(&mut self.pins, &mut self.held.pins, word)
    }

    pub fn finish(self) -> Unknown {
        self.held
    }
}

/// Make the same record mean the same in every version of one document.
pub(crate) fn share(versions: &mut [&mut DocumentData]) {
    if versions.iter().all(|held| held.symbols.unknown.is_empty()) {
        return;
    }
    let mut keeper = Keeper::default();
    for version in versions.iter_mut() {
        let own = &version.symbols.unknown;
        for graph in &mut version.graphs {
            for node in &mut graph.data.nodes {
                if let Kind::Unknown(id) = node.kind
                    && let Some(same) = own.node(id).and_then(|text| keeper.node(text))
                {
                    node.kind = Kind::Unknown(same);
                }
            }
            for edge in &mut graph.data.edges {
                for pin in [&mut edge.from.1, &mut edge.to.1] {
                    if let Pin::Word(id) = *pin
                        && let Some(same) = own.pin(id).and_then(|word| keeper.pin(word))
                    {
                        *pin = Pin::Word(same);
                    }
                }
            }
        }
    }
    let shared = keeper.finish();
    for version in versions {
        version.symbols.unknown.clone_from(&shared);
    }
}
