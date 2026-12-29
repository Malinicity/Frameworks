//! Where the declarations a document holds are declared, and the identity
//! each has there.

use super::{Origin, Symbols};
use crate::document::DocumentId;
use crate::graph::SymbolId;

/// Who declares a type, a macro or a table that a document holds.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub enum Source {
    #[default]
    Here,
    /// The engine does: its name, cases and discriminants are the engine's.
    Engine,
    /// Another document does, and this one holds it as it was when it was
    /// last taken. `parts` are the identities its fields, cases or tunnels
    /// have there, in their order.
    Elsewhere {
        origin: Origin,
        parts: Vec<SymbolId>,
    },
}

impl Source {
    pub const fn is_here(&self) -> bool {
        matches!(self, Self::Here)
    }

    pub const fn is_engine(&self) -> bool {
        matches!(self, Self::Engine)
    }

    pub const fn origin(&self) -> Option<Origin> {
        match self {
            Self::Elsewhere { origin, .. } => Some(*origin),
            Self::Here | Self::Engine => None,
        }
    }

    /// Whether it names each of `count` parts, if it names any.
    pub(super) const fn fits(&self, count: usize) -> bool {
        match self {
            Self::Elsewhere { parts, .. } => parts.len() == count,
            Self::Here | Self::Engine => true,
        }
    }

    fn each(
        &self,
        id: SymbolId,
        held: impl Iterator<Item = SymbolId>,
        visit: &mut impl FnMut(SymbolId, Origin),
    ) {
        let Self::Elsewhere { origin, parts } = self else {
            return;
        };
        visit(id, *origin);
        for (part, symbol) in held.zip(parts) {
            let document = origin.document;
            let symbol = *symbol;
            visit(part, Origin { document, symbol });
        }
    }
}

impl Symbols {
    /// What the document holds of others: the identity each thing has here,
    /// and the one it has where it is declared.
    pub fn borrowed(&self) -> Vec<(SymbolId, Origin)> {
        let mut held = Vec::new();
        let mut add = |id, origin| held.push((id, origin));
        for item in &self.structures {
            let parts = item.fields.iter().map(|field| field.id);
            item.source.each(item.id, parts, &mut add);
        }
        for item in &self.enumerations {
            let parts = item.cases.iter().map(|case| case.id);
            item.source.each(item.id, parts, &mut add);
        }
        for item in &self.macros {
            let tunnels = item.inputs.iter().chain(&item.outputs);
            let parts = tunnels.map(|tunnel| tunnel.id);
            item.source.each(item.id, parts, &mut add);
        }
        for (id, source) in self.table_sources() {
            source.each(id, std::iter::empty(), &mut add);
        }
        for import in &self.imports {
            if let Some(origin) = import.origin() {
                add(import.id, origin);
            }
            for member in &import.members {
                add(member.id, member.origin);
                for taken in member.shape.ports() {
                    let origin = Origin {
                        document: member.origin.document,
                        symbol: taken.origin,
                    };
                    add(taken.port.id, origin);
                }
            }
        }
        held
    }

    /// The other documents this one takes anything of.
    pub fn documents(&self) -> impl Iterator<Item = DocumentId> + '_ {
        let structures = self.structures.iter().map(|item| &item.source);
        let enumerations = self.enumerations.iter().map(|item| &item.source);
        let macros = self.macros.iter().map(|item| &item.source);
        let tables = self.table_sources().map(|(_, source)| source);
        let held = structures.chain(enumerations).chain(macros).chain(tables);
        let held = held.filter_map(Source::origin);
        let imports = self.imports.iter().map(|import| import.document);
        held.map(|origin| origin.document).chain(imports)
    }

    fn table_sources(&self) -> impl Iterator<Item = (SymbolId, &Source)> {
        let contents = self.contents.iter();
        contents.filter_map(|held| Some((held.id, &held.table()?.source)))
    }

    /// Who declares the type, macro or table `id`, or the one `id` is a part of.
    pub fn source(&self, id: SymbolId) -> Option<&Source> {
        let structure = self.structure(id);
        if let Some(item) = structure.or_else(|| Some(self.field(id)?.0)) {
            return Some(&item.source);
        }
        let mut enumerations = self.enumerations.iter();
        let known = enumerations.find(|item| item.id == id || item.case(id).is_some());
        if let Some(item) = known {
            return Some(&item.source);
        }
        let mut macros = self.macros.iter();
        let known = macros.find(|item| {
            let mut tunnels = item.inputs.iter().chain(&item.outputs);
            item.id == id || tunnels.any(|tunnel| tunnel.id == id)
        });
        if let Some(item) = known {
            return Some(&item.source);
        }
        Some(&self.content(id)?.table()?.source)
    }

    /// Whether `id` is declared by the engine or by another document, so
    /// nothing of it can be changed here.
    pub fn is_foreign(&self, id: SymbolId) -> bool {
        self.source(id).is_some_and(|source| !source.is_here())
    }

    /// The identity a type, a macro or a part of one has where another
    /// document declares it.
    pub fn origin(&self, id: SymbolId) -> Option<Origin> {
        let Source::Elsewhere { origin, parts } = self.source(id)? else {
            return None;
        };
        let place = if let Some((item, _)) = self.field(id) {
            item.fields.iter().position(|field| field.id == id)
        } else {
            let mut cases = self.enumerations.iter();
            let cases = cases.find(|item| item.case(id).is_some());
            let case = cases.and_then(|item| item.cases.iter().position(|case| case.id == id));
            let mut tunnels = self.macros.iter();
            case.or_else(|| {
                tunnels.find_map(|item| {
                    let mut tunnels = item.inputs.iter().chain(&item.outputs);
                    tunnels.position(|tunnel| tunnel.id == id)
                })
            })
        };
        let Some(place) = place else {
            return Some(*origin);
        };
        Some(Origin {
            document: origin.document,
            symbol: *parts.get(place)?,
        })
    }
}
