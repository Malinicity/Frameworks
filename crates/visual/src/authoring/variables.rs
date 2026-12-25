//! Drafts of the changes that concern variables.

use super::plan::Draft;
use super::{Authoring, StructureError};
use crate::document::{GraphId, same_name};
use crate::graph::{
    DataType, Endpoint, GraphError, Kind, Literal, NodeTemplate, Pin, Position, Rewrite, SymbolId,
    Wire,
};
use crate::semantic::{
    Access, Accessors, Exported, Hint, Scope, SymbolError, Variable, Visibility, valid_identifier,
};

impl Authoring {
    /// A name no declaration or graph of the document uses: `base`, then
    /// `base_2`, `base_3`, and so on.
    pub(super) fn free_symbol_name(&self, base: &str) -> Box<str> {
        let taken = |name: &str| {
            let symbols = &self.symbols;
            let graphs = self
                .slots
                .iter()
                .map(|slot| crate::semantic::unqualified(&slot.name));
            let variables = symbols.variables.iter().map(|item| &*item.name);
            let ports = symbols.functions.iter();
            let ports = ports.flat_map(|f| f.inputs.iter().chain(&f.outputs));
            let signals = symbols.signals.iter().map(|item| &*item.name);
            let structures = symbols.structures.iter().map(|item| &*item.name);
            let enumerations = symbols.enumerations.iter().map(|item| &*item.name);
            let classes = symbols.classes.iter().map(|item| &*item.name);
            let imports = symbols.imports.iter().map(|item| &*item.name);
            let contents = symbols.contents.iter().map(|item| &*item.name);
            graphs
                .chain(variables)
                .chain(ports.map(|port| &*port.name))
                .chain(signals)
                .chain(structures)
                .chain(enumerations)
                .chain(classes)
                .chain(imports)
                .chain(contents)
                .any(|other| same_name(other, name))
        };
        let mut name: String = base.chars().take(56).collect();
        let stem = name.len();
        let mut number: u32 = 2;
        while taken(&name) {
            name.truncate(stem);
            name.push('_');
            name.push_str(&number.to_string());
            number = number.saturating_add(1);
        }
        name.into_boxed_str()
    }

    fn with_variable(
        &self,
        id: SymbolId,
        change: impl FnOnce(&mut Variable) -> Result<(), StructureError>,
    ) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let variable = draft
            .symbols
            .variables
            .iter_mut()
            .find(|variable| variable.id == id)
            .ok_or(StructureError::MissingSymbol)?;
        let before = variable.clone();
        change(variable)?;
        if *variable == before {
            return Err(GraphError::NoChange.into());
        }
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    pub(super) fn create_variable(
        &self,
        scope: Scope,
        ty: DataType,
    ) -> Result<Draft, StructureError> {
        if let Scope::Local(owner) = scope {
            self.symbols
                .function(owner)
                .ok_or(StructureError::MissingSymbol)?;
        }
        let mut draft = self.draft();
        let id = draft.allocate()?;
        draft.symbols.variables.push(Variable {
            id,
            name: self.free_symbol_name(match scope {
                Scope::Member => "variable",
                Scope::Local(_) => "local",
                Scope::Class(_) => "member",
            }),
            default: Literal::default_of(ty),
            access: Access::ReadWrite,
            scope,
            visibility: Visibility::Public,
            export: None,
            deprecated: None,
        });
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    /// A value of the document that every function reads and none changes: no
    /// instance owns what belongs to the document, so none could keep it.
    pub(super) fn create_constant(&self, ty: DataType) -> Result<Draft, StructureError> {
        let mut draft = self.create_variable(Scope::Member, ty)?;
        if let Some(made) = draft.symbols.variables.last_mut() {
            made.access = Access::ReadOnly;
            made.name = self.free_symbol_name("constant");
        }
        Ok(draft)
    }

    pub(super) fn rename_variable(
        &self,
        id: SymbolId,
        name: &str,
    ) -> Result<Draft, StructureError> {
        if !valid_identifier(name) {
            return Err(SymbolError::InvalidName.into());
        }
        self.with_variable(id, |variable| {
            variable.name = name.into();
            Ok(())
        })
    }

    pub(super) fn retype_variable(
        &self,
        id: SymbolId,
        ty: DataType,
    ) -> Result<Draft, StructureError> {
        let symbols = &self.symbols;
        self.with_variable(id, |variable| {
            if variable.ty() != ty {
                variable.default = Literal::default_of(ty);
            }
            let fits = symbols.is_exportable(ty);
            variable.export = variable.export.take().filter(|_| fits);
            if let Some(export) = &mut variable.export {
                // What read and wrote the other type does not serve this one.
                export.accessors = Accessors::default();
                if !export.hint.fits(ty) {
                    export.hint = Hint::None;
                }
            }
            Ok(())
        })
    }

    pub(super) fn set_default(
        &self,
        id: SymbolId,
        value: &Literal,
    ) -> Result<Draft, StructureError> {
        self.with_variable(id, |variable| {
            if variable.ty() != value.data_type() {
                return Err(GraphError::InvalidLiteral.into());
            }
            variable.default = value.clone();
            Ok(())
        })
    }

    pub(super) fn set_access(&self, id: SymbolId, access: Access) -> Result<Draft, StructureError> {
        self.with_variable(id, |variable| {
            if variable.scope == Scope::Member && access == Access::ReadWrite {
                return Err(SymbolError::ConstantValue.into());
            }
            variable.access = access;
            Ok(())
        })
    }

    pub(super) fn set_export(
        &self,
        id: SymbolId,
        export: Option<&Exported>,
    ) -> Result<Draft, StructureError> {
        let symbols = &self.symbols;
        self.with_variable(id, |variable| {
            let class = match variable.scope {
                Scope::Class(class) => class,
                _ if export.is_none() => return Ok(()),
                _ => return Err(SymbolError::InvalidExport.into()),
            };
            let served = export.is_none_or(|export| {
                symbols.is_exportable(variable.ty())
                    && symbols.serves(class, export.accessors, variable.ty())
            });
            if !served {
                return Err(SymbolError::InvalidExport.into());
            }
            variable.export = export.cloned().map(Box::new);
            Ok(())
        })
    }

    pub(super) fn delete_variable(&self, id: SymbolId) -> Result<Draft, StructureError> {
        self.symbols
            .variable(id)
            .ok_or(StructureError::MissingSymbol)?;
        let mut draft = self.draft();
        draft.symbols.variables.retain(|variable| variable.id != id);
        Ok(draft)
    }

    pub(super) fn duplicate_variable(&self, id: SymbolId) -> Result<Draft, StructureError> {
        let source = self
            .symbols
            .variable(id)
            .ok_or(StructureError::MissingSymbol)?;
        let mut base = String::from(&*source.name);
        base.push_str("_copy");
        let mut draft = self.draft();
        let mut copy = Variable {
            id: draft.allocate()?,
            name: self.free_symbol_name(&base),
            ..source.clone()
        };
        if let Some(export) = &mut copy.export {
            export.name = copy.name.clone();
            // They read and write the member that was copied.
            export.accessors = Accessors::default();
        }
        draft.outcome.symbol = Some(copy.id);
        draft.symbols.variables.push(copy);
        Ok(draft)
    }

    pub(super) fn promote(
        &self,
        graph: GraphId,
        endpoint: Endpoint,
        output: bool,
    ) -> Result<Draft, StructureError> {
        let session = self.session(graph).ok_or(GraphError::StaleRevision)?;
        let node = session
            .graph()
            .node(endpoint.node)
            .ok_or(GraphError::MissingNode)?;
        let spec = if output {
            node.contract().output(endpoint.pin)
        } else {
            node.contract().input(endpoint.pin)
        };
        let spec = spec.ok_or(GraphError::InvalidPin)?;
        let ty = spec.ty.data().ok_or(GraphError::InvalidPin)?;
        if !output && node.incoming_from(endpoint.pin).is_some() {
            return Err(GraphError::NoChange.into());
        }
        // Where the body in front can keep it.
        let function = self.symbols.function_of(self.symbols.home(graph));
        let scope = match function.map(|held| (held.id, held.runs_for())) {
            Some((_, Some(class))) => Scope::Class(class),
            Some((function, None)) => Scope::Local(function),
            None => Scope::Member,
        };
        // A value of the document is a constant, which no output can be kept in.
        let access = match scope {
            Scope::Member => Access::ReadOnly,
            Scope::Local(_) | Scope::Class(_) => Access::ReadWrite,
        };
        let mut draft = self.draft();
        let id = draft.allocate()?;
        draft.symbols.variables.push(Variable {
            id,
            name: self.free_symbol_name(&identifier_from(spec.label())),
            default: Literal::default_of(ty),
            access,
            scope,
            visibility: Visibility::Public,
            export: None,
            deprecated: None,
        });
        let (kind, offset) = if output {
            (Kind::Set(id), 270)
        } else {
            (Kind::Get(id), -230)
        };
        let position = Position::new(
            node.position().x().saturating_add(offset),
            node.position().y(),
        );
        let contract = draft
            .symbols
            .contract(kind, |id| self.name(id))
            .ok_or(GraphError::Unresolved)?;
        // A type that was deleted is left to the commit, which says that.
        let mut named = ty.nominals();
        if scope == Scope::Member && output && named.all(|id| self.symbols.declares(id)) {
            return Err(SymbolError::ConstantValue.into());
        }
        let added = Wire::Inserted(0, Pin::Value);
        let existing = Wire::Existing(endpoint);
        let rewrite = Rewrite {
            insert: Vec::from([NodeTemplate::resolved(kind, position, contract)]),
            connect: Vec::from([if output {
                (existing, added)
            } else {
                (added, existing)
            }]),
            ..Rewrite::default()
        };
        draft.rewrites.push((graph, rewrite));
        draft.outcome.symbol = Some(id);
        draft.outcome.graph = Some(graph);
        Ok(draft)
    }
}

fn identifier_from(label: &str) -> String {
    let name: String = label
        .chars()
        .map(|character| {
            if character.is_alphanumeric() {
                character
            } else {
                '_'
            }
        })
        .flat_map(char::to_lowercase)
        .collect();
    if valid_identifier(&name) {
        name
    } else {
        String::from("variable")
    }
}
