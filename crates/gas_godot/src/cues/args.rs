//! What a cue is told, as the engine reads it: nodes and names, never handles.

use crate::{component_of, node_of};
use gas_core::signals::{Actor, CueParams};
use gas_core::tags::TagId;
use gas_core::world::World;
use godot::prelude::*;

fn name_of(world: &World, tag: Option<TagId>) -> StringName {
    let name = tag.and_then(|tag| world.table().name(tag));
    StringName::from(name.map_or("", |name| name))
}

fn names(world: &World, tags: &[TagId]) -> PackedStringArray {
    let mut found = PackedStringArray::new();
    for tag in tags {
        found.push(&GString::from(&name_of(world, Some(*tag))));
    }
    found
}

/// The object an actor names; a source object need not be a node.
fn object_of(actor: Actor) -> Option<Gd<Object>> {
    match actor {
        Actor::Entity(entity) => component_of(entity).map(Gd::upcast),
        Actor::Object(id) => {
            let id = InstanceId::try_from_i64(id.cast_signed())?;
            Gd::try_from_instance_id(id).ok()
        }
    }
}

#[derive(GodotClass)]
#[class(init, base=RefCounted)]
pub struct CueArgs {
    base: Base<RefCounted>,
    #[var]
    pub cue_tag: StringName,
    /// The tag whose handler plays it: the cue's own or its nearest parent.
    #[var]
    pub matched_cue_tag: StringName,
    #[var]
    pub instigator: Option<Gd<Node>>,
    #[var]
    pub target: Option<Gd<Node>>,
    #[var]
    pub causer: Option<Gd<Node>>,
    #[var]
    pub source_object: Option<Gd<Object>>,
    #[var]
    pub magnitude: f64,
    #[var]
    pub raw_magnitude: f64,
    #[var]
    pub normalized_magnitude: f64,
    #[var]
    pub effect_level: f64,
    #[var]
    pub ability_level: f64,
    #[var]
    pub stack_count: i64,
    #[var]
    pub source_tags: PackedStringArray,
    #[var]
    pub target_tags: PackedStringArray,
    #[var]
    pub has_location: bool,
    #[var]
    pub location: Vector3,
    /// Where the aim that reached the target landed, when it landed.
    #[var]
    pub has_hit_position: bool,
    #[var]
    pub hit_position: Vector3,
}

impl CueArgs {
    /// The target, if it is still there: a hook or a listener may have freed it,
    /// and the reference to a freed node cannot even be copied.
    pub(super) fn living_target(&self) -> Option<Gd<Node>> {
        let target = self.target.as_ref();
        target.filter(|node| node.is_instance_valid()).cloned()
    }

    pub(crate) fn read(world: &World, params: &CueParams, matched: Option<TagId>) -> Gd<Self> {
        let node = |actor: Option<Actor>| actor.and_then(node_of);
        let target = params
            .target
            .and_then(|entity| node_of(world.effect_target(entity)));
        let place = params
            .hit
            .and_then(|hit| hit.place)
            .map(|place| place.position());
        let spot = |at: [f32; 3]| Vector3::new(at[0], at[1], at[2]);
        Gd::<Self>::from_init_fn(|base| Self {
            base,
            cue_tag: name_of(world, Some(params.tag)),
            matched_cue_tag: name_of(world, matched),
            instigator: node(params.instigator),
            target,
            causer: node(params.causer),
            source_object: params.source_object.and_then(object_of),
            magnitude: params.magnitude,
            raw_magnitude: params.raw_magnitude,
            normalized_magnitude: params.normalized_magnitude,
            effect_level: params.effect_level,
            ability_level: params.ability_level,
            stack_count: i64::from(params.stack_count),
            source_tags: names(world, &params.source_tags),
            target_tags: names(world, &params.target_tags),
            has_location: params.location.is_some(),
            location: params.location.map_or(Vector3::ZERO, spot),
            has_hit_position: place.is_some(),
            hit_position: place.map_or(Vector3::ZERO, spot),
        })
    }
}
