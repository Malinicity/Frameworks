//! Taking what another document lends, the first time and every time it
//! changed there.
//!
//! Whatever was taken before keeps the identity it has here, followed by the
//! one it has where it is declared.

use super::lending::{Body, Loan, Loans};
use super::plan::Draft;
use super::removal::{Renamed, remap};
use super::{Authoring, StructureError};
use crate::document::{GraphId, NamedGraph};
use crate::graph::{GraphData, GraphError, Literal, Pin, SymbolId};
use crate::semantic::{
    Carries, Case, Content, Enumeration, Held, Import, Macro, Origin, Port, RowLink, Source,
    Structure, Table, Tunnel,
};
use std::collections::BTreeMap;

/// Where what is taken lands, and what it was called by its lender.
pub(super) struct Taking {
    pub renamed: Renamed,
    /// What this document already holds, by where it is declared.
    known: BTreeMap<Origin, SymbolId>,
    /// Where the lender's names are declared.
    named: BTreeMap<SymbolId, Origin>,
    graphs: Vec<(GraphId, GraphId)>,
}

impl Taking {
    fn origin(&self, there: SymbolId) -> Result<Origin, StructureError> {
        let origin = self.named.get(&there).copied();
        origin.ok_or(StructureError::MissingSymbol)
    }

    /// The identity `there` has here, kept or new.
    fn place(
        &mut self,
        draft: &mut Draft,
        there: SymbolId,
    ) -> Result<(SymbolId, Origin), StructureError> {
        let origin = self.origin(there)?;
        let id = match self.known.get(&origin) {
            Some(id) => *id,
            None => {
                let id = draft.allocate()?;
                self.renamed.push((there, id));
                id
            }
        };
        Ok((id, origin))
    }

    /// `value` with every declaration it names as this document names it.
    pub fn value(&self, value: &Literal) -> Result<Literal, StructureError> {
        if !value.data_type().nominals().all(|id| self.knows(id)) {
            return Err(StructureError::NeedsImport);
        }
        Ok(value.renamed(&|id| remap(&self.renamed, id)))
    }

    fn graph(&self, there: GraphId) -> Option<GraphId> {
        let mut graphs = self.graphs.iter();
        Some(graphs.find(|(held, _)| *held == there)?.1)
    }

    fn knows(&self, there: SymbolId) -> bool {
        self.renamed.iter().any(|(held, _)| *held == there)
    }

    fn tunnels(
        &mut self,
        draft: &mut Draft,
        tunnels: &[Tunnel],
        parts: &mut Vec<SymbolId>,
    ) -> Result<Vec<Tunnel>, StructureError> {
        let mut held = Vec::new();
        for tunnel in tunnels {
            let (id, origin) = self.place(draft, tunnel.id)?;
            parts.push(origin.symbol);
            held.push(Tunnel {
                id,
                name: tunnel.name.clone(),
                carries: match &tunnel.carries {
                    Carries::Execution => Carries::Execution,
                    Carries::Data(value) => Carries::Data(self.value(value)?),
                },
            });
        }
        Ok(held)
    }

    /// The body of a macro in the terms of this document.
    fn body(&self, data: &GraphData) -> Result<GraphData, StructureError> {
        let mut data = data.clone();
        for node in &mut data.nodes {
            if !node.kind.mentions().all(|id| self.knows(id)) {
                return Err(StructureError::NeedsImport);
            }
            for value in node.values() {
                self.value(value)?;
            }
            node.rename(&|id| remap(&self.renamed, id));
        }
        for edge in &mut data.edges {
            for pin in [&mut edge.from.1, &mut edge.to.1] {
                if let Pin::Port(id) = *pin {
                    *pin = Pin::Port(remap(&self.renamed, id));
                }
            }
        }
        Ok(data)
    }
}

/// Put `item` where the one it replaces was, or last.
fn put<T>(items: &mut Vec<T>, item: T, same: impl Fn(&T) -> bool) {
    match items.iter_mut().find(|held| same(held)) {
        Some(held) => *held = item,
        None => items.push(item),
    }
}

impl Draft {
    /// Take every loan, each after the ones it needs.
    pub(super) fn take_loans(
        &mut self,
        own: &Authoring,
        loans: &Loans,
    ) -> Result<Taking, StructureError> {
        let held = self.symbols.borrowed();
        let mut known: BTreeMap<Origin, SymbolId> =
            held.into_iter().map(|(id, origin)| (origin, id)).collect();
        let document = own.id;
        self.symbols.each_identity(|symbol| {
            known.insert(Origin { document, symbol }, symbol);
        });
        let mut renamed = Renamed::new();
        for theirs in &loans.enumerations {
            self.carry_enumeration(theirs, &mut renamed)?;
        }
        for theirs in &loans.natives {
            self.carry_native(theirs, &mut renamed)?;
        }
        for theirs in &loans.natives {
            self.carry_members(theirs, &mut renamed)?;
        }
        for (there, origin) in &loans.named {
            if let Some(id) = known.get(origin) {
                renamed.push((*there, *id));
            }
        }
        let mut taking = Taking {
            renamed,
            known,
            named: loans.named.iter().copied().collect(),
            graphs: Vec::new(),
        };
        taking.graphs = self.places(own, loans, &taking)?;
        for loan in &loans.items {
            // What this document declares itself comes back as its own.
            if taking.origin(loan.id)?.document != own.id {
                self.take_loan(own, loan, &mut taking)?;
            }
        }
        self.drop_collapsed(own, &taking);
        Ok(taking)
    }

    /// The graph each macro that is taken has here. A collapsed graph comes
    /// before the one it was collapsed from, and names it.
    fn places(
        &mut self,
        own: &Authoring,
        loans: &Loans,
        taking: &Taking,
    ) -> Result<Vec<(GraphId, GraphId)>, StructureError> {
        let mut places = Vec::new();
        for loan in &loans.items {
            let Body::Macro { graph, .. } = &loan.body else {
                continue;
            };
            let held = taking.known.get(&taking.origin(loan.id)?);
            let held = held.and_then(|id| own.symbols.expansion(*id));
            let here = match held {
                Some(item) => item.graph,
                None => self.allocate_graph()?,
            };
            places.push((*graph, here));
        }
        Ok(places)
    }

    /// Let go of the graphs collapsed inside a macro that is taken again and
    /// no longer has them.
    fn drop_collapsed(&mut self, own: &Authoring, taking: &Taking) {
        let here = |graph| taking.graphs.iter().any(|(_, held)| *held == graph);
        let gone = |item: &Macro| {
            own.is_borrowed(item.graph) && item.parent.is_some_and(here) && !here(item.graph)
        };
        let lost = self.symbols.macros.iter().filter(|item| gone(item));
        self.remove.extend(lost.map(|item| item.graph));
        self.symbols.macros.retain(|item| !gone(item));
    }

    fn take_loan(
        &mut self,
        own: &Authoring,
        loan: &Loan,
        taking: &mut Taking,
    ) -> Result<(), StructureError> {
        let (id, origin) = taking.place(self, loan.id)?;
        let name = loan.name.clone();
        let mut parts = Vec::new();
        match &loan.body {
            Body::Class => {
                let import = Import::of_class(id, name, origin);
                if self.symbols.import(id).is_none() {
                    self.symbols.imports.push(import);
                }
            }
            Body::Structure(ports, links) => {
                let mut fields = Vec::new();
                for port in ports {
                    let (id, origin) = taking.place(self, port.id)?;
                    parts.push(origin.symbol);
                    fields.push(Port {
                        id,
                        name: port.name.clone(),
                        default: taking.value(&port.default)?,
                    });
                }
                // A link to a structure that names this one back is left to
                // the build, which reads it where it is declared.
                let here = links.iter().filter(|link| taking.knows(link.of));
                let mut row_links: Vec<RowLink> = here
                    .map(|link| RowLink {
                        field: remap(&taking.renamed, link.field),
                        of: remap(&taking.renamed, link.of),
                    })
                    .collect();
                row_links.sort_unstable_by_key(|link| link.field);
                let item = Structure {
                    id,
                    name,
                    // Only the document that declares it counts them.
                    version: 1,
                    fields,
                    row_links,
                    source: Source::Elsewhere { origin, parts },
                };
                put(&mut self.symbols.structures, item, |held| held.id == id);
            }
            Body::Table { of } => {
                if !taking.knows(*of) {
                    return Err(StructureError::NeedsImport);
                }
                let table = Table {
                    of: remap(&taking.renamed, *of),
                    rows: Vec::new(),
                    source: Source::Elsewhere { origin, parts },
                };
                let what = Held::Table(table);
                let item = Content { id, name, what };
                put(&mut self.symbols.contents, item, |held| held.id == id);
            }
            Body::Enumeration { next, cases } => {
                let mut held = Vec::new();
                for case in cases {
                    let (id, origin) = taking.place(self, case.id)?;
                    parts.push(origin.symbol);
                    held.push(Case {
                        id,
                        name: case.name.clone(),
                        discriminant: case.discriminant,
                    });
                }
                let item = Enumeration {
                    id,
                    name,
                    next: *next,
                    cases: held,
                    source: Source::Elsewhere { origin, parts },
                };
                put(&mut self.symbols.enumerations, item, |held| held.id == id);
            }
            Body::Macro {
                graph,
                parent,
                inputs,
                outputs,
                data,
            } => {
                let inputs = taking.tunnels(self, inputs, &mut parts)?;
                let outputs = taking.tunnels(self, outputs, &mut parts)?;
                let here = taking.graph(*graph).ok_or(StructureError::MissingSymbol)?;
                let parent = parent.and_then(|parent| taking.graph(parent));
                let item = Macro {
                    id,
                    graph: here,
                    parent,
                    inputs,
                    outputs,
                    source: Source::Elsewhere { origin, parts },
                };
                put(&mut self.symbols.macros, item, |held| held.id == id);
                let data = taking.body(data)?;
                self.take_body(own, here, name, data)?;
            }
        }
        Ok(())
    }

    /// Give `graph` the body `data`, unless it has it.
    fn take_body(
        &mut self,
        own: &Authoring,
        graph: GraphId,
        name: Box<str>,
        data: GraphData,
    ) -> Result<(), StructureError> {
        let mut index = own.slots.len();
        if let Some(session) = own.session(graph) {
            let held = session.snapshot()?;
            let same =
                held.nodes == data.nodes && held.edges == data.edges && held.frames == data.frames;
            if same && own.name(graph) == Some(&*name) {
                return Ok(());
            }
            let place = own.slots.iter().position(|slot| slot.id == graph);
            index = place.ok_or(StructureError::MissingSymbol)?;
            self.remove.push(graph);
        }
        let id = graph;
        self.insert.push((index, NamedGraph { id, name, data }));
        Ok(())
    }
}

impl Authoring {
    /// Hold what another document lends, or hold it as it is there now.
    pub(super) fn borrow(&self, loans: &Loans) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let taking = draft.take_loans(self, loans)?;
        if draft.symbols == self.symbols && draft.insert.is_empty() {
            return Err(GraphError::NoChange.into());
        }
        let wanted = loans.wanted.first();
        draft.outcome.symbol = wanted.map(|id| remap(&taking.renamed, *id));
        Ok(draft)
    }
}
