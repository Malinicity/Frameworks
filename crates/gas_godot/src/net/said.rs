//! What the network says to the node it is about, emitted once the network is
//! free so that a handler may ask it again.

use super::with_net;
use crate::component::telling;
use crate::{AbilitySystemComponent, GasGrant};
use gas_core::identity::{AbilityHandle, DefinitionId};
use gas_core::net::{NetEntityId, PeerId};
use godot::prelude::*;

/// What a signal of a node has to say.
pub(super) enum Said {
    Answered(InstanceId, bool),
    Requested(InstanceId, NetEntityId, DefinitionId),
    Joined(InstanceId, PeerId),
}

/// The grant of `definition` the net entity `id` holds here.
fn grant_of(id: NetEntityId, definition: DefinitionId) -> Option<AbilityHandle> {
    with_net(|session, world| {
        let entity = session.registry().entity(id)?;
        world.abilities(entity).find(|handle| {
            world
                .ability(*handle)
                .is_some_and(|held| held.definition.id == Some(definition) && !held.pending_remove)
        })
    })
    .flatten()
}

impl Said {
    pub(super) fn emit(self) {
        let (node, signal, value) = match self {
            Self::Answered(node, accepted) => (node, "activation_answered", accepted.to_variant()),
            Self::Joined(node, peer) => (node, "network_peer_joined", peer.to_variant()),
            Self::Requested(node, id, definition) => {
                let Some(handle) = grant_of(id, definition) else {
                    return;
                };
                let grant = GasGrant::wrap(handle).to_variant();
                (node, "activation_requested", grant)
            }
        };
        if let Ok(mut component) = Gd::<AbilitySystemComponent>::try_from_instance_id(node) {
            telling(node, || {
                component.emit_signal(signal, &[value]);
            });
        }
    }
}
