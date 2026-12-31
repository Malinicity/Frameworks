//! What a document lends to another one: the types, macros and tables it declares,
//! with everything they need to mean the same there.

use super::{Authoring, StructureError};
use crate::document::GraphId;
use crate::graph::{GraphData, GraphError, Kind, SymbolId};
use crate::semantic::{Carries, Case, Enumeration, Native, Origin, Port, RowLink, Tunnel};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum Body {
    /// A class is only named: instances of it are references.
    Class,
    Structure(Vec<Port>, Vec<RowLink>),
    /// A table is only referred to: its rows stay with the lender.
    Table {
        of: SymbolId,
    },
    Enumeration {
        next: u32,
        cases: Vec<Case>,
    },
    Macro {
        /// The body, as the lender numbers its graphs, and the one it was
        /// collapsed from.
        graph: GraphId,
        parent: Option<GraphId>,
        inputs: Vec<Tunnel>,
        outputs: Vec<Tunnel>,
        data: Box<GraphData>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Loan {
    /// Its identity in the lending document.
    pub id: SymbolId,
    pub name: Box<str>,
    pub body: Body,
}

/// Declarations to take, each after the ones it needs. Identities are those
/// of the lending document.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Loans {
    pub(super) items: Vec<Loan>,
    /// Where each thing the lender can name is declared.
    pub(super) named: Vec<(SymbolId, Origin)>,
    pub(super) natives: Vec<Native>,
    pub(super) enumerations: Vec<Enumeration>,
    /// What was asked for.
    pub(super) wanted: Vec<SymbolId>,
}

struct Gather<'a> {
    from: &'a Authoring,
    items: Vec<Loan>,
    seen: Vec<SymbolId>,
}

impl Gather<'_> {
    fn values<'v>(
        &mut self,
        values: impl Iterator<Item = &'v crate::graph::Literal>,
    ) -> Result<(), StructureError> {
        for value in values {
            for id in value.data_type().nominals() {
                self.add(id)?;
            }
        }
        Ok(())
    }

    fn add(&mut self, id: SymbolId) -> Result<(), StructureError> {
        if self.seen.contains(&id) {
            return Ok(());
        }
        self.seen.push(id);
        let symbols = &self.from.symbols;
        let (name, body) = if let Some(item) = symbols.structure(id) {
            self.values(item.fields.iter().map(|field| &field.default))?;
            // The structures whose rows its fields name go before it.
            for link in &item.row_links {
                self.add(link.of)?;
            }
            let body = Body::Structure(item.fields.clone(), item.row_links.clone());
            (item.name.clone(), body)
        } else if let Some((owner, _)) = symbols.field(id) {
            return self.add(owner.id);
        } else if let Some(item) = symbols.enumeration(id) {
            if item.source.is_engine() {
                return Ok(());
            }
            let body = Body::Enumeration {
                next: item.next,
                cases: item.cases.clone(),
            };
            (item.name.clone(), body)
        } else if let Some(item) = symbols.expansion(id) {
            let session = self.from.session(item.graph);
            let session = session.ok_or(StructureError::MissingSymbol)?;
            let tunnels = item.inputs.iter().chain(&item.outputs);
            self.values(tunnels.filter_map(|tunnel| match &tunnel.carries {
                Carries::Data(value) => Some(value),
                Carries::Execution => None,
            }))?;
            for node in session.graph().nodes() {
                let kind = node.kind();
                if matches!(kind, Kind::Unknown(_)) {
                    return Err(GraphError::Unresolved.into());
                }
                for mentioned in kind.mentions().filter(|held| *held != id) {
                    self.add(mentioned)?;
                }
                self.values(node.values())?;
            }
            let name = self.from.name(item.graph);
            let body = Body::Macro {
                graph: item.graph,
                parent: item.parent,
                inputs: item.inputs.clone(),
                outputs: item.outputs.clone(),
                data: Box::new(session.snapshot()?),
            };
            (name.ok_or(StructureError::MissingSymbol)?.into(), body)
        } else if let Some(class) = symbols.class(id) {
            (class.name.clone(), Body::Class)
        } else if let Some(import) = symbols.import(id).filter(|held| held.symbol.is_some()) {
            (import.name.clone(), Body::Class)
        } else if let Some((held, table)) = symbols
            .content(id)
            .and_then(|held| Some((held, held.table()?)))
        {
            self.add(table.of)?;
            (held.name.clone(), Body::Table { of: table.of })
        } else if symbols.content(id).is_some() {
            return Err(StructureError::KeptHere);
        } else {
            // A member is found by its identity where it is taken, and what
            // the engine declares is the same in every document.
            return Ok(());
        };
        self.items.push(Loan { id, name, body });
        Ok(())
    }
}

impl Authoring {
    /// What another document needs to hold `ids`, types, macros or tables this one
    /// can name.
    pub fn lend(&self, ids: &[SymbolId]) -> Result<Loans, StructureError> {
        let mut gather = Gather {
            from: self,
            items: Vec::new(),
            seen: Vec::new(),
        };
        for id in ids {
            gather.add(*id)?;
        }
        let mut named = self.symbols.borrowed();
        named.sort_unstable_by_key(|(id, _)| *id);
        let mut own = Vec::new();
        self.symbols.each_identity(|id| {
            if named.binary_search_by_key(&id, |(held, _)| *held).is_err() {
                let document = self.id;
                own.push((
                    id,
                    Origin {
                        document,
                        symbol: id,
                    },
                ));
            }
        });
        named.extend(own);
        let (natives, enumerations) = self.natives_behind(gather.seen);
        Ok(Loans {
            items: gather.items,
            named,
            natives,
            enumerations,
            wanted: ids.to_vec(),
        })
    }

    /// The records of the engine that `used`, and what they need, name.
    pub(super) fn natives_behind(
        &self,
        mut used: Vec<SymbolId>,
    ) -> (Vec<Native>, Vec<Enumeration>) {
        let symbols = &self.symbols;
        let mut natives = Vec::new();
        for native in &symbols.natives {
            let mut copy = native.clone();
            copy.members.retain(|member| used.contains(&member.id));
            for member in &copy.members {
                let values = member.shape.defaults();
                used.extend(values.flat_map(|value| value.data_type().nominals()));
            }
            natives.push(copy);
        }
        natives.retain(|native| !native.members.is_empty() || used.contains(&native.id));
        let native = symbols.enumerations.iter();
        let native = native.filter(|held| held.source.is_engine() && used.contains(&held.id));
        (natives, native.cloned().collect())
    }
}
