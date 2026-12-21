//! The way in: who may say it, whether it was said before, and what it does.

use super::activation::MAX_REQUEST_PEERS;
use super::{AUTHORITY_PEER, Session};
use crate::net::{Body, Message, MessageKind, NetNotice, NetRefusal, PeerId, accepts, decode};
use crate::world::World;
use std::collections::BTreeSet;

/// How far behind the newest a message may still arrive.
const REPLAY_WINDOW: i64 = 1024;

/// The messages taken from one peer.
#[derive(Debug, Default)]
pub(super) struct Replay {
    highest: i64,
    seen: BTreeSet<i64>,
}

impl Session {
    pub fn receive(
        &mut self,
        world: &mut World,
        from: PeerId,
        packet: &[u8],
    ) -> Result<(), NetRefusal> {
        let message = match decode(packet, self.names.as_ref()) {
            Ok(message) => message,
            Err(error) => {
                let reason = NetRefusal::Decode(error);
                self.refused(None, None, reason);
                return Err(reason);
            }
        };
        let taken = self.admit(world, &message, from);
        if let Err(reason) = taken {
            self.refused(Some(message.entity), Some(message.kind), reason);
        }
        self.report_ends();
        taken
    }

    pub(super) fn admit(
        &mut self,
        world: &mut World,
        message: &Message,
        from: PeerId,
    ) -> Result<(), NetRefusal> {
        self.envelope(message, from)?;
        match message.kind {
            kind if kind.is_state() => self.take_state(world, message, true),
            MessageKind::StateAck => self.acknowledge(message, from),
            MessageKind::StateResync => self.honour_resync(world, message, from),
            _ => {
                self.reserve(message, from)?;
                self.act(world, message, from, true)
            }
        }
    }

    /// What can be told from the message and its sender alone.
    fn envelope(&self, message: &Message, from: PeerId) -> Result<(), NetRefusal> {
        if !message.is_complete() {
            return Err(NetRefusal::Incomplete);
        }
        if !accepts(self.role, message) {
            return Err(NetRefusal::WrongDirection);
        }
        if !self.identified(message, from) {
            return Err(NetRefusal::PeerMismatch);
        }
        Ok(())
    }

    fn identified(&self, message: &Message, from: PeerId) -> bool {
        use MessageKind as Kind;
        if !self.is_authority() {
            return from == AUTHORITY_PEER;
        }
        // Requests and states check their sender where they are honoured.
        let about_the_entity = matches!(
            message.kind,
            Kind::TargetData
                | Kind::GenericConfirm
                | Kind::GenericCancel
                | Kind::InputPressed
                | Kind::InputReleased
                | Kind::GameplayEvent
        );
        if !about_the_entity {
            return from > 0;
        }
        message.prediction.is_none_or(|key| key.peer == from)
            && self.registry.is_owned_by(message.entity, from)
    }

    fn fresh(&self, message: &Message, from: PeerId) -> bool {
        let held = self.replay.get(&from);
        let highest = held.map_or(0, |held| held.highest);
        message.sequence > (highest - REPLAY_WINDOW).max(0)
            && held.is_none_or(|held| !held.seen.contains(&message.sequence))
    }

    /// Take a message once.
    fn reserve(&mut self, message: &Message, from: PeerId) -> Result<(), NetRefusal> {
        if self.strict && !self.replay.contains_key(&from) && self.replay.len() >= MAX_REQUEST_PEERS
        {
            return Err(NetRefusal::Policy);
        }
        if !self.fresh(message, from) {
            return Err(NetRefusal::AlreadyApplied);
        }
        let held = self.replay.entry(from).or_default();
        held.highest = held.highest.max(message.sequence);
        held.seen.insert(message.sequence);
        let oldest = held.highest - REPLAY_WINDOW;
        held.seen.retain(|sequence| *sequence > oldest);
        Ok(())
    }

    /// Whether `message` would be taken, changing nothing.
    pub(super) fn would_take(
        &mut self,
        world: &mut World,
        message: &Message,
        from: PeerId,
    ) -> Result<(), NetRefusal> {
        match message.kind {
            kind if kind.is_state() => self.take_state(world, message, false),
            MessageKind::StateAck | MessageKind::StateResync => Err(NetRefusal::Policy),
            _ if !self.fresh(message, from) => Err(NetRefusal::AlreadyApplied),
            _ => self.act(world, message, from, false),
        }
    }

    /// Whether a member of a batch is worth looking into.
    pub(super) fn admits(&self, message: &Message, from: PeerId) -> bool {
        self.envelope(message, from).is_ok() && self.registry.entity(message.entity).is_some()
    }

    fn act(
        &mut self,
        world: &mut World,
        message: &Message,
        from: PeerId,
        apply: bool,
    ) -> Result<(), NetRefusal> {
        use MessageKind as Kind;
        if self.strict && message.kind == Kind::ActivationRequest {
            return self.honour_request(world, message, from, apply);
        }
        let id = message.entity;
        let entity = self.registry.entity(id).ok_or(NetRefusal::UnknownEntity)?;
        match message.kind {
            Kind::Grant | Kind::Revoke => {
                let definition = message
                    .definition
                    .filter(|definition| self.catalog.knows(*definition))
                    .ok_or(NetRefusal::UnknownDefinition)?;
                if apply {
                    self.note(if message.kind == Kind::Grant {
                        NetNotice::Granted {
                            entity: id,
                            definition,
                        }
                    } else {
                        NetNotice::Revoked {
                            entity: id,
                            definition,
                        }
                    });
                }
                Ok(())
            }
            Kind::ActivationRequest => self.honour_request(world, message, from, apply),
            Kind::ActivationConfirm
            | Kind::ActivationReject
            | Kind::ActivationFinished
            | Kind::ActivationCancelled => self.settle(world, message, apply),
            Kind::Batch => self.honour_batch(world, message, from),
            Kind::TargetData => self.honour_aim(world, message, apply),
            Kind::GenericConfirm => {
                if apply {
                    world.confirm(entity);
                }
                Ok(())
            }
            Kind::GenericCancel => {
                if apply {
                    world.cancel_input(entity);
                }
                Ok(())
            }
            Kind::GameplayEvent => self.honour_event(world, message, apply),
            Kind::InputPressed | Kind::InputReleased => self.honour_input(world, message, apply),
            Kind::Cue => {
                if let (true, Body::Cue(cue)) = (apply, &message.body) {
                    self.note(NetNotice::Cue {
                        entity: id,
                        cue: cue.clone(),
                    });
                }
                Ok(())
            }
            Kind::StateSnapshot | Kind::StateDelta | Kind::StateAck | Kind::StateResync => Ok(()),
        }
    }
}
