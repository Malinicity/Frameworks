//! What the network says to the node it is about, emitted once the network is
//! free so that a handler may ask it again.

use super::with_net;
use crate::freeing::telling;
use crate::host::with_told;
use crate::kept::release;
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

/// The signals of a node the network says, made once.
fn signal_name(at: usize) -> Option<StringName> {
    with_told(|told| {
        if told.network.is_empty() {
            let names = [
                "activation_answered",
                "activation_requested",
                "network_peer_joined",
            ];
            told.network = names.into_iter().map(StringName::from).collect();
        }
        told.network.get(at).cloned()
    })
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
        let (node, signal) = match self {
            Self::Answered(node, _) => (node, 0),
            Self::Requested(node, ..) => (node, 1),
            Self::Joined(node, _) => (node, 2),
        };
        let Ok(mut component) = Gd::<AbilitySystemComponent>::try_from_instance_id(node) else {
            return;
        };
        let Some(name) = signal_name(signal) else {
            return;
        };
        // A signal nobody is connected to costs its question and no more.
        if !component.has_connections(&name) {
            return;
        }
        let mut grant = None;
        let value = match self {
            Self::Answered(_, accepted) => accepted.to_variant(),
            Self::Joined(_, peer) => peer.to_variant(),
            Self::Requested(_, id, definition) => {
                let Some(handle) = grant_of(id, definition) else {
                    return;
                };
                let value = GasGrant::told(handle);
                let said = value.to_variant();
                grant = Some(value);
                said
            }
        };
        let arguments = [value];
        telling(|| {
            component.emit_signal(&name, &arguments);
        });
        // The arguments go first: what nobody kept is free to be written again.
        drop(arguments);
        if let Some(grant) = grant {
            release(grant);
        }
    }
}
