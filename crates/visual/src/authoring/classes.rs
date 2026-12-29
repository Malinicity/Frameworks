//! Drafts of the changes that concern classes: creation, membership,
//! inheritance and imports from other documents.

use super::overrides::release_overrides;
use super::plan::Draft;
use super::{Authoring, StructureError};
use crate::catalog::Offer;
use crate::document::DocumentId;
use crate::graph::{GraphError, Literal, SymbolId};
use crate::semantic::{
    Access, Class, ClassSort, Import, Receiver, Scope, Settings, SymbolError, Visibility,
    unqualified, valid_identifier,
};

impl Authoring {
    pub(super) fn create_class(&self) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let id = draft.allocate()?;
        let name = self.free_symbol_name("Class");
        draft.symbols.classes.push(Class::new(id, name));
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

    pub(super) fn set_deprecated(
        &self,
        id: SymbolId,
        note: Option<&str>,
    ) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let symbols = &mut draft.symbols;
        let variable = symbols.variables.iter_mut().find(|item| item.id == id);
        // A local is used only inside the function that declares it.
        let variable = variable.filter(|item| !matches!(item.scope, Scope::Local(_)));
        let slot = if let Some(item) = variable {
            &mut item.deprecated
        } else {
            let found = symbols.functions.iter_mut().find(|item| item.id == id);
            &mut found.ok_or(StructureError::MissingSymbol)?.deprecated
        };
        let note = note.map(Box::from);
        if *slot == note {
            return Err(GraphError::NoChange.into());
        }
        *slot = note;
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
            if scope == Scope::Member {
                variable.access = Access::ReadOnly;
            }
        } else if let Some(signal) = symbols.signals.iter_mut().find(|i| i.id == id) {
            if signal.owner == owner {
                return Err(GraphError::NoChange.into());
            }
            if owner.is_none() {
                return Err(SymbolError::SignalOwner.into());
            }
            signal.owner = owner;
        } else {
            let found = symbols.functions.iter_mut().find(|i| i.id == id);
            let function = found.ok_or(StructureError::MissingSymbol)?;
            if function.owner == owner {
                return Err(GraphError::NoChange.into());
            }
            function.owner = owner;
            if owner.is_none() {
                function.receiver = Receiver::Instance;
                function.settle();
            }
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

    fn with_class(
        &self,
        id: SymbolId,
        change: impl FnOnce(&mut Class),
    ) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let found = draft.symbols.classes.iter_mut().find(|i| i.id == id);
        let class = found.ok_or(StructureError::MissingSymbol)?;
        let before = class.clone();
        change(class);
        if *class == before {
            return Err(GraphError::NoChange.into());
        }
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }

    pub(super) fn set_abstract(
        &self,
        class: SymbolId,
        is_abstract: bool,
    ) -> Result<Draft, StructureError> {
        self.with_class(class, |item| {
            item.sort = match (item.sort, is_abstract) {
                (ClassSort::Interface, _) => ClassSort::Interface,
                (_, true) => ClassSort::Abstract,
                (_, false) => ClassSort::Concrete,
            };
        })
    }

    pub(super) fn set_ability(
        &self,
        class: SymbolId,
        ability: bool,
    ) -> Result<Draft, StructureError> {
        self.with_class(class, |item| item.ability = ability)
    }

    /// Give `member`, which `class` inherits, another beginning in it, or
    /// the one it has where it is declared.
    pub(super) fn set_start(
        &self,
        class: SymbolId,
        member: SymbolId,
        value: Option<&Literal>,
    ) -> Result<Draft, StructureError> {
        let fits = |value: &Literal| self.symbols.starts(class, member, value.data_type());
        if !value.is_none_or(fits) {
            return Err(SymbolError::InvalidStart.into());
        }
        self.with_class(class, |item| {
            item.defaults.retain(|(id, _)| *id != member);
            if let Some(value) = value {
                let place = item.defaults.partition_point(|(id, _)| *id < member);
                item.defaults.insert(place, (member, value.clone()));
            }
        })
    }

    pub(super) fn reparent(
        &self,
        class: SymbolId,
        base: Option<SymbolId>,
    ) -> Result<Draft, StructureError> {
        rebased(self.draft(), class, base)
    }

    /// Make `class` extend a class of the engine, taken in the same step.
    pub(super) fn extend(&self, class: SymbolId, base: &Offer) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let base = draft.take(base)?;
        rebased(draft, class, Some(base))
    }

    pub(super) fn configure(&self, settings: &Settings) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        if draft.symbols.settings == *settings {
            return Err(GraphError::NoChange.into());
        }
        draft.symbols.settings = settings.clone();
        Ok(draft)
    }

    pub(super) fn import_class(
        &self,
        document: DocumentId,
        symbol: Option<SymbolId>,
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
        let import = Import::of(id, name.into(), document, symbol);
        draft.symbols.imports.push(import);
        draft.outcome.symbol = Some(id);
        Ok(draft)
    }
}

fn rebased(
    mut draft: Draft,
    class: SymbolId,
    base: Option<SymbolId>,
) -> Result<Draft, StructureError> {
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
