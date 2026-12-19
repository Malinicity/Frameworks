//! Interfaces: classes that only state functions, for others to have.
//!
//! An interface has no members of its own kind and no instance. A class says
//! which ones it has, and then an object of it is also one of theirs: it goes
//! where they are asked for, and a call through them reaches its function of
//! the same name.

use super::{Origin, Receiver, Scope, SymbolError, Symbols, Visibility};
use crate::graph::SymbolId;

/// What a class is there for.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ClassSort {
    /// To make objects.
    #[default]
    Concrete,
    /// Only to be inherited from.
    Abstract,
    /// Only to state functions.
    Interface,
}

impl Symbols {
    /// Whether `class`, declared here or imported, is an interface.
    pub fn is_interface(&self, class: SymbolId) -> bool {
        if let Some(declared) = self.class(class) {
            return declared.sort == ClassSort::Interface;
        }
        let import = self.import(class);
        import.is_some_and(|held| {
            held.origin()
                .is_some_and(|own| held.implements.contains(&own))
        })
    }

    /// The interfaces `class` says it has, not those of what it inherits.
    pub fn interfaces(&self, class: SymbolId) -> Vec<SymbolId> {
        if let Some(declared) = self.class(class) {
            return declared.implements.clone();
        }
        let Some(import) = self.import(class) else {
            return Vec::new();
        };
        let stated = |other: &&super::Import| {
            let origin: Option<Origin> = other.origin();
            other.id != class && origin.is_some_and(|origin| import.implements.contains(&origin))
        };
        let others = self.imports.iter().filter(stated);
        others.map(|other| other.id).collect()
    }

    /// Whether the objects of `class` extend what those of `interface` must.
    pub fn suits(&self, class: SymbolId, interface: SymbolId) -> bool {
        let wanted = self.engine_lineage(interface);
        let first = wanted.first();
        first.is_none_or(|name| self.engine_lineage(class).contains(name))
    }

    pub(super) fn admit_interfaces(&self) -> Result<(), SymbolError> {
        for class in &self.classes {
            let ordered = class.implements.is_sorted_by(|a, b| a < b);
            let known = |id: &SymbolId| match self.class(*id) {
                Some(held) => held.sort == ClassSort::Interface,
                None => self.import(*id).is_some_and(|held| held.symbol.is_some()),
            };
            let based = class.base.is_some_and(|base| self.is_interface(base));
            if based || !ordered || !class.implements.iter().all(known) {
                return Err(SymbolError::InvalidInterface);
            }
            if class.sort != ClassSort::Interface {
                continue;
            }
            let extends = class.base.is_some_and(|base| self.native(base).is_none());
            let variable = |scope: Scope| scope == Scope::Class(class.id);
            let keeps = self.variables.iter().any(|held| variable(held.scope));
            let emits = self.signals.iter().any(|held| held.owner == Some(class.id));
            let mut own = self.functions.iter();
            let states = own.all(|held| {
                held.owner != Some(class.id)
                    || held.receiver == Receiver::Instance
                        && held.visibility == Visibility::Public
                        && held.overrides.is_none()
            });
            if extends || keeps || emits || !states || !class.implements.is_empty() {
                return Err(SymbolError::InvalidInterface);
            }
        }
        Ok(())
    }
}
