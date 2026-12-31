//! Telling the clients about a cue, and reading one back.

use super::Session;
use crate::identity::EntityId;
use crate::net::{Body, CueWire, Message, MessageKind, NetEntityId, NetRefusal};
use crate::signals::{Actor, CueParams};
use crate::tags::TagId;
use crate::world::World;
use std::rc::Rc;

impl Session {
    /// The network identity of an actor: an attached entity, or the one
    /// whose avatar it is.
    fn identity_of(&self, world: &World, actor: Actor) -> Option<NetEntityId> {
        match actor {
            Actor::Entity(entity) => self.registry.id_of(entity),
            Actor::Object(_) => self.registry.ids().find(|&id| {
                self.registry
                    .entity(id)
                    .is_some_and(|entity| world.effect_target(entity) == actor)
            }),
        }
    }

    fn entity_of(&self, id: Option<NetEntityId>) -> Option<EntityId> {
        id.and_then(|id| self.registry.entity(id))
    }

    /// Tell every client to play a cue about an entity.
    pub fn send_cue(
        &mut self,
        world: &World,
        id: NetEntityId,
        params: &CueParams,
    ) -> Result<(), NetRefusal> {
        if !self.is_authority() {
            return Err(NetRefusal::Policy);
        }
        let name = |tag: TagId| world.table().name(tag).map(Rc::<str>::from);
        let names = |tags: &[TagId]| tags.iter().filter_map(|&tag| name(tag)).collect();
        let actor = |actor: Option<Actor>| actor.and_then(|a| self.identity_of(world, a));
        let mut wire = CueWire::new(name(params.tag).ok_or(NetRefusal::Policy)?);
        wire.matched = params.matched_tag.and_then(name);
        wire.instigator = actor(params.instigator);
        wire.target = params.target.and_then(|held| self.registry.id_of(held));
        wire.source = actor(params.source_object);
        wire.causer = actor(params.causer);
        wire.raw_magnitude = params.raw_magnitude;
        wire.normalized_magnitude = params.normalized_magnitude;
        wire.effect_level = params.effect_level;
        wire.ability_level = params.ability_level;
        wire.stacks = i64::from(params.stack_count);
        wire.source_tags = names(&params.source_tags);
        wire.target_tags = names(&params.target_tags);
        wire.location = params.location;
        wire.normal = params.normal;
        let mut message = Message::new(MessageKind::Cue, id);
        message.body = Body::Cue(wire);
        self.publish(message, None)
    }

    /// A received cue in this end's terms. None if it names a tag unknown
    /// here or a count that is not one.
    pub fn cue_params(&self, world: &World, wire: &CueWire) -> Option<CueParams> {
        let tag = |name: &Rc<str>| world.table().find(name);
        let tags = |names: &[Rc<str>]| names.iter().map(tag).collect::<Option<Vec<_>>>();
        let avatar = |id| self.entity_of(id).map(|entity| world.effect_target(entity));
        let mut params = CueParams::new(tag(&wire.tag)?);
        if let Some(matched) = &wire.matched {
            params.matched_tag = Some(tag(matched)?);
        }
        params.instigator = avatar(wire.instigator);
        params.target = self.entity_of(wire.target);
        params.source_object = avatar(wire.source);
        params.causer = avatar(wire.causer);
        params.raw_magnitude = wire.raw_magnitude;
        params.magnitude = wire.raw_magnitude;
        params.normalized_magnitude = wire.normalized_magnitude;
        params.effect_level = wire.effect_level;
        params.ability_level = wire.ability_level;
        params.stack_count = u32::try_from(wire.stacks).ok()?;
        params.source_tags = tags(&wire.source_tags)?;
        params.target_tags = tags(&wire.target_tags)?;
        params.location = wire.location;
        params.normal = wire.normal;
        Some(params)
    }
}
