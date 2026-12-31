//! The names both ends give to definitions and attributes.

use crate::identity::{AttributeId, DefinitionId};
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CatalogError {
    Empty,
    Duplicate,
    /// Two names that hash to one number would activate one for the other.
    Collision,
}

#[derive(Clone, Debug, Default)]
pub struct Catalog {
    definitions: BTreeMap<DefinitionId, Box<str>>,
    attributes: Vec<(Rc<str>, AttributeId)>,
}

impl Catalog {
    /// The identity a definition of this name travels under.
    pub fn register(&mut self, name: &str) -> Result<DefinitionId, CatalogError> {
        let id = DefinitionId::from_path(name).ok_or(CatalogError::Empty)?;
        match self.definitions.get(&id) {
            Some(held) if **held == *name => Err(CatalogError::Duplicate),
            Some(_) => Err(CatalogError::Collision),
            None => {
                self.definitions.insert(id, name.into());
                Ok(id)
            }
        }
    }

    pub fn knows(&self, id: DefinitionId) -> bool {
        self.definitions.contains_key(&id)
    }

    pub(crate) fn name(&self, id: DefinitionId) -> Option<&str> {
        self.definitions.get(&id).map(|name| &**name)
    }

    /// Name an attribute so that its value travels.
    pub fn attribute(&mut self, name: &str, id: AttributeId) -> Result<(), CatalogError> {
        if name.is_empty() {
            return Err(CatalogError::Empty);
        }
        if self
            .attributes
            .iter()
            .any(|(held, other)| **held == *name || *other == id)
        {
            return Err(CatalogError::Duplicate);
        }
        self.attributes.push((name.into(), id));
        Ok(())
    }

    pub fn attributes(&self) -> impl Iterator<Item = (&Rc<str>, AttributeId)> + '_ {
        self.attributes.iter().map(|(name, id)| (name, *id))
    }

    pub fn attribute_id(&self, name: &str) -> Option<AttributeId> {
        self.attributes
            .iter()
            .find(|(held, _)| **held == *name)
            .map(|(_, id)| *id)
    }
}
