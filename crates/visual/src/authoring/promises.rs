//! What a class owes to the interfaces it has.

use super::plan::Draft;
use super::{Authoring, StructureError};
use crate::graph::{GraphError, SymbolId};
use crate::semantic::{ClassSort, Receiver, SymbolError, Symbols, Visibility};

impl Authoring {
    /// The functions `interface` states.
    fn stated(symbols: &Symbols, interface: SymbolId) -> Vec<SymbolId> {
        let own = symbols.functions.iter();
        let own = own.filter(|held| held.owner == Some(interface));
        let taken = symbols.import(interface).into_iter();
        let taken = taken.flat_map(|held| held.members.iter().map(|member| member.id));
        own.map(|held| held.id).chain(taken).collect()
    }

    /// The function of `class` that stands for `stated`, one of an interface:
    /// the one with its name and its signature, that anyone may call.
    pub fn provider(&self, class: SymbolId, stated: SymbolId) -> Option<SymbolId> {
        let symbols = &self.symbols;
        let name = self.plain_name(symbols, stated)?;
        let fits = |id: &SymbolId| {
            let held = symbols.membership(*id);
            held.is_some_and(|(owner, visibility)| {
                visibility == Visibility::Public
                    && !symbols.is_interface(owner)
                    && symbols.inherits(class, owner)
            }) && self.plain_name(symbols, *id) == Some(name)
                && symbols.alike(*id, stated)
        };
        let alone = |receiver: Receiver| receiver == Receiver::Static;
        let own = symbols.functions.iter();
        let own = own.filter(|held| !alone(held.receiver));
        let taken = symbols.imports.iter().flat_map(|held| &held.members);
        let taken = taken.filter(|held| !alone(held.receiver));
        let mut all = own.map(|held| held.id).chain(taken.map(|held| held.id));
        all.find(fits)
    }

    /// Every function of an interface `class` has, with the one that stands
    /// for it where there is one.
    pub fn owed(&self, class: SymbolId) -> Vec<(SymbolId, Option<SymbolId>)> {
        let symbols = &self.symbols;
        let interfaces = symbols.interfaces(class).into_iter();
        let stated = interfaces.flat_map(|held| Self::stated(symbols, held));
        stated
            .map(|stated| (stated, self.provider(class, stated)))
            .collect()
    }

    pub(super) fn create_interface(&self) -> Result<Draft, StructureError> {
        let mut draft = self.create_class()?;
        if let Some(made) = draft.symbols.classes.last_mut() {
            made.sort = ClassSort::Interface;
            made.name = self.free_symbol_name("Interface");
        }
        Ok(draft)
    }

    /// Say that `class` has `interface`, and give it the functions it lacks;
    /// or that it no longer has it, which leaves its functions alone.
    pub(super) fn implement(
        &self,
        class: SymbolId,
        interface: SymbolId,
        has: bool,
    ) -> Result<Draft, StructureError> {
        let mut draft = self.draft();
        let mut classes = draft.symbols.classes.iter_mut();
        let held = classes.find(|held| held.id == class);
        let held = held.ok_or(StructureError::MissingSymbol)?;
        let place = held.implements.binary_search(&interface);
        draft.outcome.symbol = Some(class);
        match (has, place) {
            (false, Ok(at)) => {
                held.implements.remove(at);
                return Ok(draft);
            }
            (false, Err(_)) => return Err(GraphError::NoChange.into()),
            (true, Err(at)) => held.implements.insert(at, interface),
            (true, Ok(_)) => {}
        }
        if !draft.symbols.is_interface(interface) {
            return Err(SymbolError::InvalidInterface.into());
        }
        if !draft.symbols.suits(class, interface) {
            return Err(StructureError::UnsuitedClass);
        }
        let mut given = false;
        for stated in Self::stated(&self.symbols, interface) {
            if self.provider(class, stated).is_none() {
                self.give(&mut draft, class, stated, None)?;
                given = true;
            }
        }
        if place.is_ok() && !given {
            return Err(GraphError::NoChange.into());
        }
        // The class is what was changed, whatever was written for it.
        draft.outcome.symbol = Some(class);
        draft.outcome.graph = None;
        Ok(draft)
    }
}
