//! What an item prototype brings to the entity that wears or uses it.

use super::grants::{Bundle, Grants, Kind};
use crate::ids::ItemProtoId;
use gas_core::effects::EffectDefinition;
use gas_core::tags::{TagId, TagQuery};
use gas_core::world::AbilityDefinition;
use std::rc::Rc;

/// What using an item does.
#[derive(Clone)]
pub enum Consume {
    /// Applied to the user.
    Effect(Rc<EffectDefinition>),
    /// Granted for the run and taken away when it ends.
    Ability(Rc<AbilityDefinition>),
}

/// The GAS side of one prototype.
#[derive(Clone)]
pub struct Kit {
    /// Names the source of what the item grants; one allocation per prototype.
    pub source: Rc<str>,
    /// What the owner must hold to wear it.
    pub requirement: TagQuery,
    pub tags: Vec<TagId>,
    pub abilities: Vec<Rc<AbilityDefinition>>,
    /// Applied while it is worn; each must last until removed and carry no cue.
    pub effects: Vec<Rc<EffectDefinition>>,
    /// The tag that carries state slot `i` into the effects as a magnitude set
    /// by the caller.
    pub state_tags: Vec<TagId>,
    pub consume: Option<Consume>,
}

/// The kits of a game, by prototype.
#[derive(Clone, Default)]
pub struct Kits {
    by_proto: Vec<Option<Kit>>,
}

impl Kits {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the kit of a prototype. A kit whose effects cannot be worn and taken
    /// away again is refused, as is one whose bundle cannot be brought.
    pub fn set(&mut self, proto: ItemProtoId, kit: Kit) -> bool {
        let Ok(index) = usize::try_from(proto.0) else {
            return false;
        };
        let bundle = Bundle {
            kind: Kind::Worn,
            source: &kit.source,
            tags: &kit.tags,
            abilities: &kit.abilities,
            effects: &kit.effects,
            by_caller: &[],
        };
        if Grants::validate(&bundle).is_err() {
            return false;
        }
        if self.by_proto.len() <= index {
            self.by_proto.resize(index + 1, None);
        }
        match self.by_proto.get_mut(index) {
            Some(held) => {
                *held = Some(kit);
                true
            }
            None => false,
        }
    }

    #[must_use]
    pub fn get(&self, proto: ItemProtoId) -> Option<&Kit> {
        self.by_proto
            .get(usize::try_from(proto.0).ok()?)
            .and_then(Option::as_ref)
    }
}
