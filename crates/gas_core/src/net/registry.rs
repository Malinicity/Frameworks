//! Which number on the wire is which entity, who owns it and how much of it
//! the others are told.

use super::NetEntityId;
use crate::identity::EntityId;
use std::collections::BTreeMap;

pub type PeerId = i64;

/// How much of an entity reaches a peer that does not own it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReplicationMode {
    Full,
    /// The owner gets effects, the others do not.
    Mixed,
    Minimal,
}

#[derive(Clone, Copy, Debug)]
struct Binding {
    entity: EntityId,
    owner: Option<PeerId>,
    mode: Option<ReplicationMode>,
}

#[derive(Debug, Default)]
pub struct Registry {
    bindings: BTreeMap<NetEntityId, Binding>,
}

impl Registry {
    /// Bind a number to an entity. Saying it again is fine; changing the
    /// entity, the owner or the mode this way is refused.
    pub fn register(
        &mut self,
        id: NetEntityId,
        entity: EntityId,
        owner: Option<PeerId>,
        mode: Option<ReplicationMode>,
    ) -> bool {
        if let Some(held) = self.bindings.get(&id) {
            return held.entity == entity
                && held.owner == owner
                && (mode.is_none() || held.mode == mode);
        }
        if self.id_of(entity).is_some() {
            return false;
        }
        let binding = Binding {
            entity,
            owner,
            mode,
        };
        self.bindings.insert(id, binding);
        true
    }

    pub fn entity(&self, id: NetEntityId) -> Option<EntityId> {
        self.bindings.get(&id).map(|held| held.entity)
    }

    pub fn id_of(&self, entity: EntityId) -> Option<NetEntityId> {
        self.bindings
            .iter()
            .find(|(_, held)| held.entity == entity)
            .map(|(id, _)| *id)
    }

    pub fn ids(&self) -> impl Iterator<Item = NetEntityId> + '_ {
        self.bindings.keys().copied()
    }

    pub fn len(&self) -> usize {
        self.bindings.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bindings.is_empty()
    }

    pub fn owner_of(&self, id: NetEntityId) -> Option<PeerId> {
        self.bindings.get(&id)?.owner
    }

    pub fn is_owned_by(&self, id: NetEntityId, peer: PeerId) -> bool {
        self.owner_of(id) == Some(peer)
    }

    pub fn set_owner(&mut self, id: NetEntityId, owner: Option<PeerId>) -> bool {
        let held = self.bindings.get_mut(&id);
        held.map(|held| held.owner = owner).is_some()
    }

    pub fn set_mode(&mut self, id: NetEntityId, mode: Option<ReplicationMode>) -> bool {
        let held = self.bindings.get_mut(&id);
        held.map(|held| held.mode = mode).is_some()
    }

    pub fn mode_of(&self, id: NetEntityId, fallback: ReplicationMode) -> ReplicationMode {
        match self.bindings.get(&id).and_then(|held| held.mode) {
            Some(mode) => mode,
            None => fallback,
        }
    }

    pub fn forget(&mut self, id: NetEntityId) {
        self.bindings.remove(&id);
    }
}
