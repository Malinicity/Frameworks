//! What a cue is told, as the engine reads it: nodes and names, never handles.

use super::tag_of;
use crate::facade::tag_name;
use crate::kept::Reused;
use crate::report::report;
use crate::{component_of, node_of, with_world};
use gas_core::signals::{Actor, CueParams};
use gas_core::tags::TagId;
use gas_core::world::World;
use godot::prelude::*;

fn write_tags(world: &World, into: &mut PackedStringArray, tags: &[TagId]) {
    if into.len() != tags.len() {
        into.resize(tags.len());
    }
    // A list somebody copied is copied by the engine before it is written.
    for (slot, tag) in into.as_mut_slice().iter_mut().zip(tags) {
        *slot = tag_name(world, *tag).1;
    }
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
    #[var]
    pub has_normal: bool,
    /// The way the surface at `location` faces.
    #[var]
    pub normal: Vector3,
    /// Where the aim that reached the target landed, when it landed.
    #[var]
    pub has_hit_position: bool,
    #[var]
    pub hit_position: Vector3,
    /// Whether the list of kept values holds it.
    listed: bool,
}

impl Reused for CueArgs {
    fn listed(&self) -> bool {
        self.listed
    }

    fn list(&mut self) {
        self.listed = true;
    }

    fn forget(&mut self) {
        self.source_object = None;
    }
}

impl CueArgs {
    /// The target, if it is still there: a hook or a listener may have freed it,
    /// and the reference to a freed node cannot even be copied.
    pub(super) fn living_target(&self) -> Option<Gd<Node>> {
        let target = self.target.as_ref();
        target.filter(|node| node.is_instance_valid()).cloned()
    }

    /// Say what `params` says, in this value: every field is written.
    pub(super) fn write(&mut self, world: &World, params: &CueParams, matched: Option<TagId>) {
        let node = |actor: Option<Actor>| actor.and_then(node_of);
        let place = params
            .hit
            .and_then(|hit| hit.place)
            .map(|place| place.position());
        let spot = |at: [f32; 3]| Vector3::new(at[0], at[1], at[2]);
        self.cue_tag = tag_name(world, params.tag).0;
        self.matched_cue_tag = matched.map_or_else(StringName::default, |tag| {
            let (name, _) = tag_name(world, tag);
            name
        });
        self.instigator = node(params.instigator);
        self.target = params
            .target
            .and_then(|entity| node_of(world.effect_target(entity)));
        self.causer = node(params.causer);
        self.source_object = params.source_object.and_then(object_of);
        self.magnitude = params.magnitude;
        self.raw_magnitude = params.raw_magnitude;
        self.normalized_magnitude = params.normalized_magnitude;
        self.effect_level = params.effect_level;
        self.ability_level = params.ability_level;
        self.stack_count = i64::from(params.stack_count);
        write_tags(world, &mut self.source_tags, &params.source_tags);
        write_tags(world, &mut self.target_tags, &params.target_tags);
        self.has_location = params.location.is_some();
        self.location = params.location.map_or(Vector3::ZERO, spot);
        self.has_normal = params.normal.is_some();
        self.normal = params.normal.map_or(Vector3::ZERO, spot);
        self.has_hit_position = place.is_some();
        self.hit_position = place.map_or(Vector3::ZERO, spot);
    }

    /// What code makes to play a cue itself: what the core gives a cue of
    /// `name` on a target, with `target` as the target and its instigator.
    /// None, said in the error list, when the tag is not declared or there is
    /// no world to ask.
    pub(super) fn made(name: &str, target: Option<Gd<Node>>, magnitude: f64) -> Option<Gd<Self>> {
        let tag = tag_of(name)?;
        let mut params = CueParams::new(tag);
        params.set_magnitude(magnitude, 0.0, 1.0);
        let mut args = Self::new_gd();
        match with_world(|world| args.bind_mut().write(world, &params, Some(tag))) {
            Ok(()) => {
                let mut held = args.bind_mut();
                held.instigator = target.clone();
                held.target = target;
                drop(held);
                Some(args)
            }
            Err(error) => {
                report(&["GAS_Core: ", error.reason()]);
                None
            }
        }
    }
}
