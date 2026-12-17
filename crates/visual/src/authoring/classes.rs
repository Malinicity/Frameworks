//! Drafts of the changes that concern classes: creation, membership,
//! inheritance, overriding and imports from other documents.

use super::plan::Draft;
use super::{Authoring, StructureError};
use crate::document::DocumentId;
use crate::graph::{GraphError, SymbolId};
use crate::semantic::{
    Class, Function, Import, Port, Scope, Shape, SymbolError, Symbols, TakenPort, Visibility,
    unqualified, valid_identifier,
};

impl Symbols {
    /// Whether `target` is a function `function` may replace: declared here or
    /// taken from an imported class, inherited from a strict ancestor of its
    /// class, and not private.
    pub(super) fn may_override(&self, function: &Function, target: SymbolId) -> bool {
        let inherited = || {
            self.purity(target)?;
            let class = function.owner?;
            let (owner, visibility) = self.membership(target)?;
            Some(class != owner && self.inherits(class, owner) && visibility != Visibility::Private)
        };
        inherited() == Some(true)
    }

    /// Whether `function` takes and returns the same types in the same order
    /// as `target`, a function declared here or taken, and is as pure.
    pub(super) fn same_signature(&self, function: &Function, target: SymbolId) -> bool {
        let own = || function.inputs.iter().map(Port::ty);
        let results = || function.outputs.iter().map(Port::ty);
        if let Some(local) = self.function(target) {
            return function.purity == local.purity
                && own().eq(local.inputs.iter().map(Port::ty))
                && results().eq(local.outputs.iter().map(Port::ty));
        }
        let Some((_, member)) = self.taken(target) else {
            return false;
        };
        let Shape::Function {
            purity,
            inputs,
            outputs,
        } = &member.shape
        else {
            return false;
        };
        let ty = |taken: &TakenPort| taken.port.ty();
        function.purity == *purity
            && own().eq(inputs.iter().map(ty))
            && results().eq(outputs.iter().map(ty))
    }
}

impl Authoring {
    pub(super) fn create_class(&self) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let id = draft.allocate()?;
        draft.symbols.classes.push(Class {
            id,
            name: self.free_symbol_name("Class"),
            base: None,
        });
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    pub(super) fn set_visibility(
        &self,
        id: SymbolId,
        visibility: Visibility,
    ) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let symbols = &mut draft.symbols;
        let slot = if let Some(item) = symbols.variables.iter_mut().find(|i| i.id == id) {
            &mut item.visibility
        } else if let Some(item) = symbols.functions.iter_mut().find(|i| i.id == id) {
            &mut item.visibility
        } else {
            let found = symbols.signals.iter_mut().find(|i| i.id == id);
            &mut found.ok_or(StructureError::MissingSymbol)?.visibility
        };
        if *slot == visibility {
            return Err(GraphError::NoChange.into());
        }
        *slot = visibility;
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    pub(super) fn set_owner(
        &self,
        id: SymbolId,
        owner: Option<SymbolId>,
    ) -> Result<Draft, StructureError> {
        let class = match owner {
            Some(class) => Some(
                self.symbols
                    .class(class)
                    .ok_or(StructureError::MissingSymbol)?,
            ),
            None => None,
        };
        let mut draft = self.draft();
        let symbols = &mut draft.symbols;
        if let Some(variable) = symbols.variables.iter_mut().find(|i| i.id == id) {
            let scope = match (variable.scope, owner) {
                (Scope::Local(_), _) => return Err(StructureError::MissingSymbol),
                (_, Some(class)) => Scope::Class(class),
                (_, None) => Scope::Member,
            };
            if variable.scope == scope {
                return Err(GraphError::NoChange.into());
            }
            variable.scope = scope;
        } else if let Some(signal) = symbols.signals.iter_mut().find(|i| i.id == id) {
            if signal.owner == owner {
                return Err(GraphError::NoChange.into());
            }
            signal.owner = owner;
        } else {
            let found = symbols.functions.iter_mut().find(|i| i.id == id);
            let function = found.ok_or(StructureError::MissingSymbol)?;
            if function.owner == owner {
                return Err(GraphError::NoChange.into());
            }
            function.owner = owner;
            let body = self.name(function.graph).ok_or(GraphError::StaleRevision)?;
            let name = unqualified(body);
            let renamed = match class {
                Some(class) => {
                    let mut qualified = String::from(&*class.name);
                    qualified.push('.');
                    qualified.push_str(name);
                    qualified
                }
                None => String::from(name),
            };
            draft.renames.push((function.graph, renamed.into()));
        }
        draft.impact.overrides += release_overrides(&mut draft.symbols);
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    pub(super) fn reparent(
        &self,
        class: SymbolId,
        base: Option<SymbolId>,
    ) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let found = draft.symbols.classes.iter_mut().find(|i| i.id == class);
        let item = found.ok_or(StructureError::MissingSymbol)?;
        if item.base == base {
            return Err(GraphError::NoChange.into());
        }
        item.base = base;
        if base.is_some_and(|base| draft.symbols.lineage(base).any(|step| step == class)) {
            return Err(SymbolError::InheritanceCycle.into());
        }
        draft.impact.overrides += release_overrides(&mut draft.symbols);
        draft.outcome.symbol = Some(class);
        Ok(draft)
    }

    pub(super) fn set_override(
        &self,
        function: SymbolId,
        target: Option<SymbolId>,
    ) -> Result<Draft, StructureError> {
        let symbols = &self.symbols;
        let current = symbols
            .function(function)
            .ok_or(StructureError::MissingSymbol)?;
        if current.overrides == target {
            return Err(GraphError::NoChange.into());
        }
        if let Some(target) = target {
            let inherited = match symbols.function(target) {
                Some(local) => self.name(local.graph).map(unqualified),
                None => {
                    let taken = symbols.taken(target);
                    Some(&*taken.ok_or(StructureError::MissingSymbol)?.1.name)
                }
            };
            let own = self.name(current.graph).map(unqualified);
            if !symbols.may_override(current, target)
                || own != inherited
                || !symbols.same_signature(current, target)
            {
                return Err(StructureError::IncompatibleOverride);
            }
        }
        let mut draft = self.draft();
        for item in &mut draft.symbols.functions {
            if item.id == function {
                item.overrides = target;
            }
        }
        draft.outcome.symbol = Some(function);
        Ok(draft)
    }

    pub(super) fn import_class(
        &self,
        document: DocumentId,
        symbol: SymbolId,
        name: &str,
    ) -> Result<Draft, StructureError> {
        if !valid_identifier(name) {
            return Err(SymbolError::InvalidName.into());
        }
        let known = self.symbols.imports.iter();
        let mut known = known.map(|import| (import.document, import.symbol));
        if document == self.id || known.any(|pair| pair == (document, symbol)) {
            return Err(StructureError::InvalidImport);
        }
        let mut draft = self.draft();
        let id = draft.allocate()?;
        draft.symbols.imports.push(Import {
            id,
            name: name.into(),
            document,
            symbol,
            lineage: Vec::new(),
            members: Vec::new(),
            withheld: Vec::new(),
        });
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }
}

/// Drop every override whose target is gone or no longer inherited. Returns
/// how many were dropped.
pub(super) fn release_overrides(symbols: &mut Symbols) -> usize {
    let stale: Vec<SymbolId> = symbols
        .functions
        .iter()
        .filter(|function| {
            let target = function.overrides;
            target.is_some_and(|target| !symbols.may_override(function, target))
        })
        .map(|function| function.id)
        .collect();
    for function in &mut symbols.functions {
        if stale.contains(&function.id) {
            function.overrides = None;
        }
    }
    stale.len()
}

impl Authoring {
    /// The functions that `function` could be declared to override, each with
    /// the name it is offered under.
    pub fn override_targets(&self, function: SymbolId) -> Vec<(SymbolId, String)> {
        let symbols = &self.symbols;
        let Some(function) = symbols.function(function) else {
            return Vec::new();
        };
        let local = symbols.functions.iter().filter_map(|candidate| {
            Some((candidate.id, String::from(self.name(candidate.graph)?)))
        });
        let taken = symbols.imports.iter().flat_map(|import| {
            import.members.iter().map(|member| {
                let mut name = String::from(&*import.name);
                name.push('.');
                name.push_str(&member.name);
                (member.id, name)
            })
        });
        let offered = local.chain(taken);
        offered
            .filter(|(id, _)| symbols.may_override(function, *id))
            .collect()
    }
}
