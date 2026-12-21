//! What a game declares in code, found again by name. The names give the
//! definitions the identity the network and saved state speak.

mod validate;

pub use validate::{Code, Finding, Place, Query, Severity};

use crate::effects::EffectDefinition;
use crate::identity::{AttributeId, DefinitionId};
use crate::net::{Catalog, CatalogError};
use crate::world::{AbilityDefinition, SetSetup, TagRelationship, World};
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Default)]
pub struct Library {
    catalog: Catalog,
    effects: BTreeMap<String, Rc<EffectDefinition>>,
    abilities: BTreeMap<String, Rc<AbilityDefinition>>,
    sets: BTreeMap<String, SetSetup>,
    relationships: BTreeMap<String, Rc<[TagRelationship]>>,
}

fn unused<T>(held: &BTreeMap<String, T>, name: &str) -> Result<(), CatalogError> {
    if name.is_empty() {
        Err(CatalogError::Empty)
    } else if held.contains_key(name) {
        Err(CatalogError::Duplicate)
    } else {
        Ok(())
    }
}

impl Library {
    pub fn attribute(&mut self, name: &str, id: AttributeId) -> Result<(), CatalogError> {
        self.catalog.attribute(name, id)
    }

    pub fn effect(
        &mut self,
        name: &str,
        mut definition: EffectDefinition,
    ) -> Result<DefinitionId, CatalogError> {
        let id = self.catalog.register(name)?;
        definition.id = Some(id);
        self.effects.insert(name.into(), Rc::new(definition));
        Ok(id)
    }

    pub fn ability(
        &mut self,
        name: &str,
        mut definition: AbilityDefinition,
    ) -> Result<DefinitionId, CatalogError> {
        let id = self.catalog.register(name)?;
        definition.id = Some(id);
        definition.name = name.into();
        self.abilities.insert(name.into(), Rc::new(definition));
        Ok(id)
    }

    pub fn set(&mut self, name: &str, setup: SetSetup) -> Result<(), CatalogError> {
        unused(&self.sets, name)?;
        self.sets.insert(name.into(), setup);
        Ok(())
    }

    pub fn relationships(
        &mut self,
        name: &str,
        rules: Vec<TagRelationship>,
    ) -> Result<(), CatalogError> {
        unused(&self.relationships, name)?;
        self.relationships.insert(name.into(), rules.into());
        Ok(())
    }

    /// Tell a world every definition, so effects and replication find them.
    pub fn publish(&self, world: &mut World) {
        for definition in self.effects.values() {
            world.define(Rc::clone(definition));
        }
        for definition in self.abilities.values() {
            world.define_ability(Rc::clone(definition));
        }
    }

    pub fn find_effect(&self, name: &str) -> Option<&Rc<EffectDefinition>> {
        self.effects.get(name)
    }

    /// The name a definition was declared under.
    pub fn effect_name(&self, definition: &Rc<EffectDefinition>) -> Option<&str> {
        let mut named = self.effects.iter();
        named.find_map(|(name, held)| Rc::ptr_eq(held, definition).then_some(name.as_str()))
    }

    pub fn find_ability(&self, name: &str) -> Option<&Rc<AbilityDefinition>> {
        self.abilities.get(name)
    }

    pub fn find_set(&self, name: &str) -> Option<&SetSetup> {
        self.sets.get(name)
    }

    pub fn find_relationships(&self, name: &str) -> Option<&Rc<[TagRelationship]>> {
        self.relationships.get(name)
    }

    pub fn attribute_id(&self, name: &str) -> Option<AttributeId> {
        self.catalog.attribute_id(name)
    }

    /// The names, for a network session.
    pub fn catalog(&self) -> &Catalog {
        &self.catalog
    }
}
