//! Taking the members of an imported class, and taking them again after the
//! class changed in its own document.
//!
//! A member is followed by the identity it has where it is declared, so a
//! rename there keeps the nodes and connections made here, and any other
//! change arrives as a plan that states what it removes before it does.

use super::imports::{ImportedClass, Member, MemberKind};
use super::lending::Loans;
use super::plan::Draft;
use super::removal::{Renamed, remap};
use super::{Authoring, StructureError};
use crate::document::DocumentId;
use crate::graph::{GraphError, Literal, SymbolId};
use crate::semantic::{
    Enumeration, Import, Native, Origin, Port, Receiver, Shape, Taken, TakenPort,
};
use std::collections::BTreeMap;

/// What an imported class offers at one moment, in the terms of the document
/// that imports it. Its members still carry their identities from where they
/// are declared; committing an update gives them local ones.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Interface {
    lineage: Vec<Origin>,
    roots: Vec<Box<str>>,
    implements: Vec<Origin>,
    members: Vec<Taken>,
    withheld: Vec<Box<str>>,
    /// Members whose types arrive with them, as their document names those.
    pending: Vec<(Loans, Vec<Taken>)>,
    /// Every member in the order it is stated in, the waiting ones included.
    order: Vec<Origin>,
}

impl Interface {
    /// Whether something was taken for `import` and is no longer what its
    /// class offers. An import nothing was ever taken for is not out of date.
    pub(super) fn outdates(&self, import: &Import) -> bool {
        !import.takes_nothing() && !self.matches(import)
    }

    /// Whether `import` already holds this interface.
    pub fn matches(&self, import: &Import) -> bool {
        let mut held = import.members.clone();
        for member in &mut held {
            member.id = member.origin.symbol;
            for taken in member.shape.ports_mut() {
                taken.port.id = taken.origin;
            }
        }
        held == self.members
            && import.lineage == self.lineage
            && import.roots == self.roots
            && import.implements == self.implements
            && import.withheld == self.withheld
    }
}

/// Say with the names of this document what `shape` says with another's.
fn rename(shape: &mut Shape, renamed: &Renamed) {
    let value = |held: &mut Literal| *held = held.renamed(&|id| remap(renamed, id));
    if let Shape::Variable { default, .. } | Shape::Constant(default) = shape {
        value(default);
    }
    for taken in shape.ports_mut() {
        value(&mut taken.port.default);
    }
}

/// What `member` is, as its document states it.
fn shape_of(member: &Member<'_>) -> Option<Shape> {
    let symbols = &member.document.symbols;
    let ports = |ports: &[Port]| -> Vec<TakenPort> {
        let carry = |port: &Port| TakenPort::plain(port.id, port.clone());
        ports.iter().map(carry).collect()
    };
    Some(match member.kind {
        MemberKind::Variable(_) => {
            let variable = symbols.variable(member.id)?;
            Shape::Variable {
                default: variable.default.clone(),
                access: variable.access,
            }
        }
        MemberKind::Constant => Shape::Constant(symbols.variable(member.id)?.default.clone()),
        MemberKind::Function => {
            let function = symbols.function(member.id)?;
            Shape::Function {
                purity: function.purity,
                inputs: ports(&function.inputs),
                outputs: ports(&function.outputs),
            }
        }
        MemberKind::Signal => Shape::Signal {
            parameters: ports(&symbols.signal(member.id)?.parameters),
        },
    })
}

impl Authoring {
    /// What the class behind the import `id` offers now. `None` if `id` is
    /// not an import, or if the class or one of its bases cannot be resolved
    /// against the documents `open` can supply: a partial answer would read
    /// as members having been removed.
    pub fn interface_of<'a>(
        &self,
        id: SymbolId,
        open: impl Fn(DocumentId) -> Option<&'a Authoring>,
    ) -> Option<Interface> {
        self.offered(id, open, false)
    }

    /// The same, with the types of other documents its members need, so that
    /// none is withheld for lack of one.
    pub fn interface_with_types<'a>(
        &self,
        id: SymbolId,
        open: impl Fn(DocumentId) -> Option<&'a Authoring>,
    ) -> Option<Interface> {
        self.offered(id, open, true)
    }

    fn offered<'a>(
        &self,
        id: SymbolId,
        open: impl Fn(DocumentId) -> Option<&'a Authoring>,
        types: bool,
    ) -> Option<Interface> {
        let Some(ImportedClass::Resolved {
            lineage,
            roots,
            implements,
            members,
            complete: true,
            ..
        }) = self.imported_class(id, open)
        else {
            return None;
        };
        let mut offered = Interface {
            lineage,
            roots,
            implements,
            members: Vec::new(),
            withheld: Vec::new(),
            pending: Vec::new(),
            order: Vec::new(),
        };
        let mut lacking: Vec<(&Authoring, Vec<SymbolId>, Vec<Taken>)> = Vec::new();
        let mut names: Vec<(DocumentId, Renamed)> = Vec::new();
        let import = self.symbols.import(id)?.origin();
        for member in members {
            let source = member.document;
            if !names.iter().any(|(held, _)| *held == source.id) {
                names.push((source.id, self.names_of(source)));
            }
            let known = names.iter().find(|(held, _)| *held == source.id);
            let known = known.map_or(&[][..], |(_, known)| known);
            let mut taken = Taken {
                id: member.id,
                origin: Origin {
                    document: source.id,
                    symbol: member.id,
                },
                name: member.name.into(),
                visibility: member.visibility,
                receiver: match source.symbols.function(member.id) {
                    Some(function) => function.receiver,
                    None => Receiver::Instance,
                },
                remote: source.symbols.is_remote(member.id),
                shape: shape_of(&member)?,
            };
            // A class may start what it inherits otherwise.
            if let Shape::Variable { default, .. } = &mut taken.shape
                && let Some(class) = import.filter(|origin| origin.document == source.id)
                && let Some(start) = source.symbols.start(class.symbol, member.id)
            {
                *default = start.clone();
            }
            let mut unknown: Vec<SymbolId> = Vec::new();
            for value in taken.shape.defaults() {
                let named = value.data_type().nominals();
                unknown.extend(named.filter(|id| !known.iter().any(|(there, _)| there == id)));
            }
            offered.order.push(taken.origin);
            if unknown.is_empty() {
                rename(&mut taken.shape, &known.to_vec());
                offered.members.push(taken);
                continue;
            }
            // The engine's are known by name alone: the loan has to carry them too,
            // held here or not, for what names them to be renamed.
            let defaults = taken.shape.defaults();
            let named = defaults.flat_map(|value| value.data_type().nominals());
            unknown.extend(named.filter(|id| {
                let engine = source.symbols.enumeration(*id);
                source.symbols.native(*id).is_some()
                    || engine.is_some_and(|held| held.source.is_engine())
            }));
            offered.withheld.push(member.name.into());
            match lacking.iter_mut().find(|(held, ..)| held.id == source.id) {
                Some((_, ids, members)) => {
                    ids.extend(unknown);
                    members.push(taken);
                }
                None => lacking.push((source, unknown, Vec::from([taken]))),
            }
        }
        for (source, ids, members) in lacking {
            if let (true, Ok(loans)) = (types, source.lend(&ids)) {
                offered.pending.push((loans, members));
            }
        }
        Some(offered)
    }

    /// What `source` calls each thing this document can also name, and what
    /// it is called here.
    fn names_of(&self, source: &Authoring) -> Renamed {
        let mut renamed = Renamed::new();
        for theirs in &source.symbols.natives {
            let mut natives = self.symbols.natives.iter();
            let same = |held: &&Native| held.name == theirs.name && held.sort == theirs.sort;
            renamed.extend(natives.find(same).map(|ours| (theirs.id, ours.id)));
        }
        let engine = |held: &&Enumeration| held.source.is_engine();
        for theirs in source.symbols.enumerations.iter().filter(engine) {
            let mut held = self.symbols.enumerations.iter().filter(engine);
            let Some(ours) = held.find(|held| held.name == theirs.name) else {
                continue;
            };
            renamed.push((theirs.id, ours.id));
            for case in &theirs.cases {
                let known = ours.cases.iter().find(|held| held.name == case.name);
                renamed.extend(known.map(|known| (case.id, known.id)));
            }
        }
        let here = self.symbols.borrowed();
        let here: BTreeMap<Origin, SymbolId> =
            here.into_iter().map(|(id, origin)| (origin, id)).collect();
        let theirs = source.symbols.borrowed();
        for (there, origin) in &theirs {
            if origin.document == self.id {
                renamed.push((*there, origin.symbol));
            }
            renamed.extend(here.get(origin).map(|id| (*there, *id)));
        }
        let document = source.id;
        source.symbols.each_identity(|symbol| {
            let known = here.get(&Origin { document, symbol });
            renamed.extend(known.map(|id| (symbol, *id)));
        });
        renamed
    }

    pub(super) fn update_import(
        &self,
        id: SymbolId,
        interface: &Interface,
    ) -> Result<Draft, StructureError> {
        let current = self
            .symbols
            .import(id)
            .ok_or(StructureError::MissingSymbol)?;
        if interface.matches(current) && interface.pending.is_empty() {
            return Err(GraphError::NoChange.into());
        }
        let mut draft = self.draft();
        let mut members = interface.members.clone();
        let mut withheld = interface.withheld.clone();
        for (loans, pending) in &interface.pending {
            let taking = draft.take_loans(self, loans)?;
            for mut member in pending.iter().cloned() {
                for value in member.shape.defaults() {
                    taking.value(value)?;
                }
                rename(&mut member.shape, &taking.renamed);
                withheld.retain(|name| *name != member.name);
                members.push(member);
            }
        }
        // Where its document states it, not after those that waited for nothing.
        let stated = |member: &Taken| interface.order.iter().position(|at| *at == member.origin);
        members.sort_by_cached_key(stated);
        for member in &mut members {
            let mut held = current.members.iter();
            let known = held.find(|held| held.origin == member.origin);
            member.id = match known {
                Some(known) => known.id,
                None => draft.allocate()?,
            };
            for taken in member.shape.ports_mut() {
                let kept = known.and_then(|known| {
                    let mut ports = known.shape.ports();
                    ports.find(|held| held.origin == taken.origin)
                });
                taken.port.id = match kept {
                    Some(kept) => kept.port.id,
                    None => draft.allocate()?,
                };
            }
        }
        let mut imports = draft.symbols.imports.iter_mut();
        let import = imports
            .find(|import| import.id == id)
            .ok_or(StructureError::MissingSymbol)?;
        import.lineage.clone_from(&interface.lineage);
        import.roots.clone_from(&interface.roots);
        import.implements.clone_from(&interface.implements);
        import.members = members;
        import.withheld = withheld;
        draft.impact.overrides += super::overrides::release_overrides(&mut draft.symbols);
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }
}
