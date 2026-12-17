//! Taking the members of an imported class, and taking them again after the
//! class changed in its own document.
//!
//! A member is followed by the identity it has where it is declared, so a
//! rename there keeps the nodes and connections made here, and any other
//! change arrives as a plan that states what it removes before it does.

use super::imports::{ImportedClass, Member, MemberKind};
use super::plan::Draft;
use super::{Authoring, StructureError};
use crate::document::DocumentId;
use crate::graph::{GraphError, Literal, SymbolId};
use crate::semantic::{Import, Origin, Port, Shape, Taken, TakenPort};

/// What an imported class offers at one moment, in the terms of the document
/// that imports it. Its members still carry their identities from where they
/// are declared; committing an update gives them local ones.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Interface {
    lineage: Vec<Origin>,
    members: Vec<Taken>,
    withheld: Vec<Box<str>>,
}

impl Interface {
    /// Whether something was taken for `import` and is no longer what its
    /// class offers. An import nothing was ever taken for is not out of date.
    pub(super) fn outdates(&self, import: &Import) -> bool {
        let taken =
            !(import.lineage.is_empty() && import.members.is_empty() && import.withheld.is_empty());
        taken && !self.matches(import)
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
        held == self.members && import.lineage == self.lineage && import.withheld == self.withheld
    }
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
        let Some(ImportedClass::Resolved {
            lineage,
            members,
            complete: true,
            ..
        }) = self.imported_class(id, open)
        else {
            return None;
        };
        let mut offered = Interface {
            lineage,
            members: Vec::new(),
            withheld: Vec::new(),
        };
        for member in members {
            match self.shape_of(&member) {
                Some(shape) => offered.members.push(Taken {
                    id: member.id,
                    origin: Origin {
                        document: member.document.id(),
                        symbol: member.id,
                    },
                    name: member.name.into(),
                    visibility: member.visibility,
                    shape,
                }),
                None => offered.withheld.push(member.name.into()),
            }
        }
        Some(offered)
    }

    /// `None` if the member mentions a type this document has no name for.
    fn shape_of(&self, member: &Member<'_>) -> Option<Shape> {
        let source = member.document;
        let symbols = &source.symbols;
        let ports = |ports: &[Port]| -> Option<Vec<TakenPort>> {
            let carry = |port: &Port| {
                Some(TakenPort {
                    origin: port.id,
                    port: Port {
                        id: port.id,
                        name: port.name.clone(),
                        default: self.carried_over(source, &port.default)?,
                    },
                })
            };
            ports.iter().map(carry).collect()
        };
        Some(match member.kind {
            MemberKind::Variable(_) => {
                let variable = symbols.variable(member.id)?;
                Shape::Variable {
                    default: self.carried_over(source, &variable.default)?,
                    access: variable.access,
                }
            }
            MemberKind::Function => {
                let function = symbols.function(member.id)?;
                Shape::Function {
                    purity: function.purity,
                    inputs: ports(&function.inputs)?,
                    outputs: ports(&function.outputs)?,
                }
            }
            MemberKind::Signal => Shape::Signal {
                parameters: ports(&symbols.signal(member.id)?.parameters)?,
            },
        })
    }

    /// `value` of `source`, with the classes it mentions named by the imports
    /// that stand for them here.
    fn carried_over(&self, source: &Authoring, value: &Literal) -> Option<Literal> {
        let import_of = |id: SymbolId| {
            let origin = match source.symbols.import(id) {
                Some(theirs) => (theirs.document, theirs.symbol),
                None => (source.id(), source.symbols.class(id)?.id),
            };
            let mut imports = self.symbols.imports.iter();
            let same = |i: &&Import| (i.document, i.symbol) == origin;
            Some(imports.find(same)?.id)
        };
        let mut named = value.data_type().nominals();
        if !named.all(|id| import_of(id).is_some()) {
            return None;
        }
        Some(value.renamed(&|id| match import_of(id) {
            Some(local) => local,
            None => id,
        }))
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
        if interface.matches(current) {
            return Err(GraphError::NoChange.into());
        }
        let mut draft = self.draft();
        let mut members = interface.members.clone();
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
        import.members = members;
        import.withheld.clone_from(&interface.withheld);
        draft.impact.overrides += super::classes::release_overrides(&mut draft.symbols);
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }
}
