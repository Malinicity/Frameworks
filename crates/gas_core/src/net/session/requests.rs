//! What a client asks for besides activating: aim, confirm, events, input.

use super::Session;
use crate::identity::{AbilityHandle, DefinitionId, EntityId};
use crate::net::{
    Body, EventWire, Message, MessageKind, NetAim, NetEntityId, NetHit, NetRefusal, PredictionKey,
    accepts_remote_end, accepts_remote_start,
};
use crate::signals::{EventData, TargetData, TargetHit};
use crate::world::World;
use std::num::NonZeroI64;
use std::rc::Rc;

/// Whether an entity may have aimed like this.
pub type AimCheck = Box<dyn Fn(&World, EntityId, &TargetData) -> bool>;

/// The grant of `definition` on that slot, when there is just one and its
/// rules take the input from a client.
fn permitted_input(
    world: &World,
    entity: EntityId,
    definition: DefinitionId,
    slot: i64,
    pressed: bool,
) -> Option<AbilityHandle> {
    let mut picked = world
        .abilities(entity)
        .filter_map(|handle| world.ability(handle))
        .filter(|held| {
            held.definition.id == Some(definition)
                && !held.pending_remove
                && held.input_id.map(i64::from) == Some(slot)
        });
    let only = picked.next().filter(|_| picked.next().is_none())?;
    let rules = only.definition;
    let allowed = if pressed {
        accepts_remote_start(rules.net_security_policy)
    } else {
        accepts_remote_end(
            rules.net_security_policy,
            rules.server_respects_remote_cancellation,
        )
    };
    (rules.replicate_input_directly && allowed).then_some(only.handle)
}

impl Session {
    /// Judge the aims clients send, before the waiting ability sees them.
    pub fn set_aim_check(&mut self, check: AimCheck) {
        self.aim_check = Some(check);
    }

    /// Accept this event from the clients, with the magnitude the game sets.
    pub fn allow_remote_event(&mut self, tag: &str, magnitude: f64) -> bool {
        let allowed = !tag.is_empty() && magnitude.is_finite();
        if allowed {
            self.remote_events.insert(tag.into(), magnitude);
        }
        allowed
    }

    pub fn disallow_remote_event(&mut self, tag: &str) {
        self.remote_events.remove(tag);
    }

    fn ask(&mut self, message: Message) -> Result<(), NetRefusal> {
        if self.is_authority() {
            return Err(NetRefusal::Policy);
        }
        self.publish(message, Some(super::AUTHORITY_PEER))
    }

    pub fn confirm(&mut self, id: NetEntityId) -> Result<(), NetRefusal> {
        self.ask(Message::new(MessageKind::GenericConfirm, id))
    }

    pub fn cancel(&mut self, id: NetEntityId) -> Result<(), NetRefusal> {
        self.ask(Message::new(MessageKind::GenericCancel, id))
    }

    pub fn send_input(
        &mut self,
        id: NetEntityId,
        definition: DefinitionId,
        input: u32,
        pressed: bool,
    ) -> Result<(), NetRefusal> {
        if !self.catalog.knows(definition) {
            return Err(NetRefusal::UnknownDefinition);
        }
        let kind = if pressed {
            MessageKind::InputPressed
        } else {
            MessageKind::InputReleased
        };
        let mut message = Message::new(kind, id);
        message.definition = Some(definition);
        message.body = Body::Input(i64::from(input));
        self.ask(message)
    }

    /// Tell the authority the input of a replicated ability was let go.
    pub fn release(&mut self, world: &World, id: NetEntityId, definition: DefinitionId) -> bool {
        let input = self
            .registry
            .entity(id)
            .and_then(|entity| super::activation::facts(world, entity, definition))
            .filter(|facts| facts.replicates_input)
            .and_then(|facts| facts.input);
        input.is_some_and(|input| self.send_input(id, definition, input, false).is_ok())
    }

    /// Send the aim of a run the authority numbered.
    pub fn send_target_data(
        &mut self,
        id: NetEntityId,
        run: NonZeroI64,
        key: PredictionKey,
        data: &TargetData,
    ) -> Result<(), NetRefusal> {
        let hits = data
            .hits()
            .iter()
            .map(|hit| NetHit {
                entity: hit.entity.and_then(|entity| self.registry.id_of(entity)),
                place: hit.place,
            })
            .collect();
        let mut message = Message::new(MessageKind::TargetData, id);
        message.run = Some(run);
        message.prediction = Some(key);
        message.body = Body::Aim(NetAim { hits });
        self.ask(message)
    }

    pub fn send_event(
        &mut self,
        world: &World,
        id: NetEntityId,
        event: &EventData,
    ) -> Result<(), NetRefusal> {
        let name = |tag| world.table().name(tag).map(Rc::<str>::from);
        let tags = |held: &Option<Vec<_>>| -> Vec<Rc<str>> {
            held.iter().flatten().filter_map(|&tag| name(tag)).collect()
        };
        let mut wire = EventWire::new(name(event.tag).ok_or(NetRefusal::Policy)?);
        wire.instigator = event.instigator.and_then(|held| self.registry.id_of(held));
        wire.target = event.target.and_then(|held| self.registry.id_of(held));
        wire.magnitude = event.magnitude;
        wire.instigator_tags = tags(&event.instigator_tags);
        wire.target_tags = tags(&event.target_tags);
        let mut message = Message::new(MessageKind::GameplayEvent, id);
        message.body = Body::Event(wire);
        self.ask(message)
    }

    pub(super) fn honour_aim(
        &mut self,
        world: &mut World,
        message: &Message,
        apply: bool,
    ) -> Result<(), NetRefusal> {
        let Body::Aim(aim) = &message.body else {
            return Err(NetRefusal::Incomplete);
        };
        let mut data = TargetData::new();
        for hit in &aim.hits {
            if hit.entity.is_none() && hit.place.is_none() {
                return Err(NetRefusal::TargetInvalid);
            }
            let entity = hit.entity.and_then(|id| self.registry.entity(id));
            let collider = entity
                .and_then(|entity| world.reading(entity))
                .and_then(|reading| reading.actor.avatar);
            data.push(TargetHit {
                collider,
                entity,
                place: hit.place,
            });
        }
        let named = aim.hits.iter().any(|hit| hit.entity.is_some());
        if named && data.hits().iter().all(|hit| hit.entity.is_none()) {
            return Err(NetRefusal::TargetUnknown);
        }
        let target = self
            .registry
            .entity(message.entity)
            .ok_or(NetRefusal::TargetUnreachable)?;
        let (handle, activation) = message
            .run
            .and_then(|run| self.bound.get(&(message.entity, run.get())).copied())
            .filter(|&(handle, run)| world.is_activation_current(handle, run))
            .ok_or(NetRefusal::ActivationUnknown)?;
        if let Some(check) = &self.aim_check
            && !check(world, target, &data)
        {
            return Err(NetRefusal::TargetInvalid);
        }
        if apply && !world.submit_target_data(handle, activation, &Rc::new(data)) {
            return Err(NetRefusal::ActivationUnknown);
        }
        Ok(())
    }

    /// A client's event reaches its own entity, with the game's magnitude.
    pub(super) fn honour_event(
        &mut self,
        world: &mut World,
        message: &Message,
        apply: bool,
    ) -> Result<(), NetRefusal> {
        let Body::Event(wire) = &message.body else {
            return Err(NetRefusal::Incomplete);
        };
        let refused = NetRefusal::Policy;
        let entity = self.registry.entity(message.entity).ok_or(refused)?;
        let magnitude = *self.remote_events.get(&*wire.tag).ok_or(refused)?;
        let tag = world.table().find(&wire.tag).ok_or(refused)?;
        let of_another = [wire.instigator, wire.target]
            .into_iter()
            .flatten()
            .any(|claimed| claimed != message.entity);
        if of_another || wire.definitions.iter().any(Option::is_some) || !wire.magnitude.is_finite()
        {
            return Err(refused);
        }
        if !apply {
            return Ok(());
        }
        let held: Vec<_> = world
            .tags(entity)
            .into_iter()
            .flat_map(|held| held.tags().map(|(tag, _)| tag))
            .collect();
        let mut event = EventData::new(tag);
        event.magnitude = magnitude;
        event.instigator = Some(entity);
        event.target = Some(entity);
        event.instigator_tags = Some(held.clone());
        event.target_tags = Some(held);
        world.send_event(entity, event);
        Ok(())
    }

    /// A press or release for the one grant of a definition on that slot.
    pub(super) fn honour_input(
        &mut self,
        world: &mut World,
        message: &Message,
        apply: bool,
    ) -> Result<(), NetRefusal> {
        let definition = message
            .definition
            .filter(|definition| self.catalog.knows(*definition))
            .ok_or(NetRefusal::UnknownDefinition)?;
        let Body::Input(slot) = message.body else {
            return Err(NetRefusal::Incomplete);
        };
        let refused = NetRefusal::Policy;
        let entity = self.registry.entity(message.entity).ok_or(refused)?;
        let pressed = message.kind == MessageKind::InputPressed;
        let handle = permitted_input(world, entity, definition, slot, pressed).ok_or(refused)?;
        if apply {
            world.remote_input(handle, pressed);
        }
        Ok(())
    }
}
