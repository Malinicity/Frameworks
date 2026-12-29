//! What documents name that others declare without being imported for it: rows,
//! ability graphs, calculations and dialogues. A build of the project finds them
//! among all its documents, so the judgement of one document reads them too.

use std::collections::BTreeSet;
use visual::document::DocumentData;
use visual::graph::{Kind, Service};
use visual::semantic::relations::{Target, named_cells};
use visual::semantic::{Held, RowIndex, RowKind, Symbols};

/// The most inputs of an ability node that name a row are among the first ones.
const NAMING_SLOTS: u8 = 8;

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
enum Name {
    /// The table of a kind of row.
    Rows(RowKind),
    Class(Box<str>),
    Function(Box<str>),
    Dialogue(Box<str>),
}

/// The names looked for, and the tables that are already there for them.
#[derive(Default)]
pub(super) struct Across {
    wanted: BTreeSet<Name>,
    tables: BTreeSet<RowKind>,
}

impl Across {
    /// Look for what `data` names.
    pub(super) fn seek(&mut self, data: &DocumentData) {
        rows_named(data, &mut self.wanted);
        cells_named(&data.symbols, &mut self.wanted);
    }

    /// Count the tables of `data` as there.
    pub(super) fn hold(&mut self, data: &DocumentData) {
        let rows = RowIndex::of([&data.symbols]);
        let held = RowKind::ALL.into_iter().filter(|kind| rows.holds(*kind));
        self.tables.extend(held);
    }

    pub(super) fn is_empty(&self) -> bool {
        self.wanted.is_empty()
    }

    /// Whether a build would find in `data` something that is looked for.
    pub(super) fn answered_by(&self, data: &DocumentData) -> bool {
        let symbols = &data.symbols;
        if symbols.settings.excluded || symbols.settings.tool || self.wanted.is_empty() {
            return false;
        }
        let rows = RowIndex::of([symbols]);
        self.wanted.iter().any(|name| match name {
            Name::Rows(kind) => !self.tables.contains(kind) && rows.holds(*kind),
            Name::Class(name) => symbols.classes.iter().any(|held| held.name == *name),
            Name::Function(name) => symbols.functions.iter().any(|function| {
                let mut graphs = data.graphs.iter();
                function.owner.is_none()
                    && graphs.any(|graph| graph.id == function.graph && graph.name == *name)
            }),
            Name::Dialogue(name) => symbols
                .contents
                .iter()
                .any(|held| matches!(held.what, Held::Dialogue(_)) && held.name == *name),
        })
    }
}

/// The tables whose rows the dialogues, the trees and the ability nodes name.
fn rows_named(data: &DocumentData, wanted: &mut BTreeSet<Name>) {
    let contents = data.symbols.contents.iter();
    let beats = contents.flat_map(|held| held.what.rows_named());
    let beats = beats.filter(|(_, row)| row.name().is_some());
    wanted.extend(beats.map(|(kind, _)| Name::Rows(kind)));
    let nodes = data.graphs.iter().flat_map(|graph| &graph.data.nodes);
    for node in nodes {
        let Kind::Service(Service::Ability(ability), _) = node.kind else {
            continue;
        };
        let tables = (0..NAMING_SLOTS).filter_map(|slot| ability.names(slot));
        let kinds = tables.filter_map(|held| RowKind::of(held.table));
        wanted.extend(kinds.map(Name::Rows));
    }
}

/// The classes, functions and dialogues the cells of the tables name.
fn cells_named(symbols: &Symbols, wanted: &mut BTreeSet<Name>) {
    for content in &symbols.contents {
        let Held::Table(table) = &content.what else {
            continue;
        };
        let structure = symbols.structure(table.of);
        let Some(structure) = structure.filter(|_| table.source.is_here()) else {
            continue;
        };
        for row in &table.rows {
            for (link, name) in named_cells(structure, &row.value) {
                let named = match link.to {
                    Target::Row(_) => continue,
                    Target::Class => Name::Class,
                    Target::Function(_) => Name::Function,
                    Target::Dialogue => Name::Dialogue,
                };
                if !name.is_empty() {
                    wanted.insert(named(name.into()));
                }
            }
        }
    }
}
