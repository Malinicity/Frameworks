//! Asking the physics of a world who is at a place, and answering as targets.
//! A line gives the first body it meets; a ball gives each entity once.

use super::request::{Ray, Sweep};
use crate::report::report;
use crate::{actor, find_for_node, with_world};
use gas_core::identity::EntityId;
use gas_core::signals::{Place, TargetData, TargetHit};
use gas_core::tags::TagId;
use gas_core::targeting::TargetFilter;
use godot::classes::{
    CircleShape2D, PhysicsDirectSpaceState2D, PhysicsDirectSpaceState3D,
    PhysicsRayQueryParameters2D, PhysicsRayQueryParameters3D, PhysicsShapeQueryParameters2D,
    PhysicsShapeQueryParameters3D, SphereShape3D, World2D, World3D,
};
use godot::prelude::*;

/// A method a body may have to name tags it carries without a component.
const OWNED_TAGS: &str = "get_owned_gameplay_tags";

/// One thing the physics met.
struct Struck {
    node: Gd<Node>,
    place: Option<Place>,
}

struct Candidate {
    struck: Struck,
    entity: Option<EntityId>,
    names: Vec<String>,
}

fn collider_of(hit: &VarDictionary) -> Option<Gd<Node>> {
    let object = hit.get("collider")?.try_to::<Gd<Object>>().ok()?;
    object.try_cast::<Node>().ok()
}

fn owned_names(node: &Gd<Node>) -> Vec<String> {
    if !node.has_method(OWNED_TAGS) {
        return Vec::new();
    }
    let Ok(said) = node.clone().try_call(OWNED_TAGS, &[]) else {
        return Vec::new();
    };
    let Ok(names) = said.try_to::<VarArray>() else {
        return Vec::new();
    };
    names
        .iter_shared()
        .map(|name| name.stringify().to_string())
        .collect()
}

fn candidates(found: Vec<Struck>) -> Vec<Candidate> {
    found
        .into_iter()
        .map(|struck| {
            let entity = find_for_node(&struck.node).and_then(|held| held.bind().entity());
            let names = owned_names(&struck.node);
            Candidate {
                struck,
                entity,
                names,
            }
        })
        .collect()
}

/// For each candidate, whether the filter accepts it. With no filter, all.
fn verdicts(
    source: Option<EntityId>,
    filter: Option<&TargetFilter>,
    held: &[Candidate],
) -> Vec<bool> {
    let Some(filter) = filter else {
        return vec![true; held.len()];
    };
    let asked = with_world(|world| {
        held.iter()
            .map(|candidate| {
                let own: Vec<TagId> = candidate
                    .names
                    .iter()
                    .filter_map(|name| world.table().find(name))
                    .collect();
                filter.accepts(world, source, candidate.entity, &own)
            })
            .collect::<Vec<_>>()
    });
    match asked {
        Ok(verdicts) => verdicts,
        Err(why) => {
            report(&[
                "targeting: the world is not there to filter (",
                why.reason(),
                ")",
            ]);
            vec![false; held.len()]
        }
    }
}

fn hit_of(candidate: &Candidate) -> TargetHit {
    let hit = TargetHit::body(
        match actor(&candidate.struck.node) {
            gas_core::signals::Actor::Object(id) => id,
            gas_core::signals::Actor::Entity(_) => 0,
        },
        candidate.entity,
    );
    match candidate.struck.place {
        Some(place) => hit.at(place),
        None => hit,
    }
}

fn take_hit(
    source: Option<EntityId>,
    filter: Option<&TargetFilter>,
    found: Vec<Struck>,
) -> TargetData {
    let mut data = TargetData::new();
    let held = candidates(found);
    let kept = verdicts(source, filter, &held);
    for (candidate, kept) in held.iter().zip(kept) {
        if kept {
            data.push(hit_of(candidate));
        }
    }
    data
}

/// A ball gives each entity once, up to the filter's limit; a body with no
/// entity is not a target.
fn take_sweep(
    source: Option<EntityId>,
    filter: Option<&TargetFilter>,
    found: Vec<Struck>,
) -> TargetData {
    let limit = filter.map_or(0, |filter| filter.max_targets);
    let mut data = TargetData::new();
    let mut reached: Vec<EntityId> = Vec::new();
    let held = candidates(found);
    let kept = verdicts(source, filter, &held);
    for (candidate, kept) in held.iter().zip(kept) {
        if limit > 0 && reached.len() >= limit {
            break;
        }
        let Some(entity) = candidate.entity.filter(|_| kept) else {
            continue;
        };
        if reached.contains(&entity) {
            continue;
        }
        reached.push(entity);
        data.push(TargetHit::body(
            object_id(&candidate.struck.node),
            Some(entity),
        ));
    }
    data
}

fn object_id(node: &Gd<Node>) -> u64 {
    node.instance_id().to_i64().cast_unsigned()
}

fn place_3d(hit: &VarDictionary) -> Option<Place> {
    let position = hit.get("position")?.try_to::<Vector3>().ok()?;
    let normal = hit.get("normal")?.try_to::<Vector3>().ok()?;
    Some(Place::Space {
        position: [position.x, position.y, position.z],
        normal: [normal.x, normal.y, normal.z],
    })
}

fn place_2d(hit: &VarDictionary) -> Option<Place> {
    let position = hit.get("position")?.try_to::<Vector2>().ok()?;
    let normal = hit.get("normal")?.try_to::<Vector2>().ok()?;
    Some(Place::Plane {
        position: [position.x, position.y],
        normal: [normal.x, normal.y],
    })
}

fn struck(hit: &VarDictionary, place: fn(&VarDictionary) -> Option<Place>) -> Option<Struck> {
    Some(Struck {
        node: collider_of(hit)?,
        place: place(hit),
    })
}

/// The first body a line meets in a flat world.
pub fn raycast_2d(source: Option<EntityId>, world: &Gd<World2D>, ray: &Ray<Vector2>) -> TargetData {
    let Some(mut space) = world.clone().get_direct_space_state() else {
        return TargetData::new();
    };
    let mut query = PhysicsRayQueryParameters2D::create_ex(ray.from, ray.to)
        .collision_mask(ray.mask)
        .done();
    let Some(query) = query.as_mut() else {
        return TargetData::new();
    };
    query.set_collide_with_bodies(ray.bodies);
    query.set_collide_with_areas(ray.areas);
    let hit = PhysicsDirectSpaceState2D::intersect_ray(&mut space, &*query);
    let found = struck(&hit, place_2d).into_iter().collect();
    take_hit(source, ray.filter.as_ref(), found)
}

/// The first body a line meets in a world of space.
pub fn raycast_3d(source: Option<EntityId>, world: &Gd<World3D>, ray: &Ray<Vector3>) -> TargetData {
    let Some(mut space) = world.clone().get_direct_space_state() else {
        return TargetData::new();
    };
    let mut query = PhysicsRayQueryParameters3D::create_ex(ray.from, ray.to)
        .collision_mask(ray.mask)
        .done();
    let Some(query) = query.as_mut() else {
        return TargetData::new();
    };
    query.set_collide_with_bodies(ray.bodies);
    query.set_collide_with_areas(ray.areas);
    let hit = PhysicsDirectSpaceState3D::intersect_ray(&mut space, &*query);
    let found = struck(&hit, place_3d).into_iter().collect();
    take_hit(source, ray.filter.as_ref(), found)
}

fn bounded(sweep_most: usize) -> i32 {
    sweep_most.clamp(1, i32::MAX as usize) as i32
}

/// Every entity with a body inside a circle.
pub fn overlap_2d(
    source: Option<EntityId>,
    world: &Gd<World2D>,
    sweep: &Sweep<Vector2>,
) -> TargetData {
    let Some(mut space) = world.clone().get_direct_space_state() else {
        return TargetData::new();
    };
    let mut shape = CircleShape2D::new_gd();
    shape.set_radius(sweep.radius.max(0.0));
    let mut query = PhysicsShapeQueryParameters2D::new_gd();
    query.set_shape(&shape);
    query.set_transform(Transform2D::from_angle_origin(0.0, sweep.center));
    query.set_collision_mask(sweep.mask);
    query.set_collide_with_bodies(sweep.bodies);
    query.set_collide_with_areas(sweep.areas);
    let hits = space
        .intersect_shape_ex(&query)
        .max_results(bounded(sweep.most))
        .done();
    let found = hits
        .iter_shared()
        .filter_map(|hit| struck(&hit, |_| None))
        .collect();
    take_sweep(source, sweep.filter.as_ref(), found)
}

/// Every entity with a body inside a sphere.
pub fn overlap_3d(
    source: Option<EntityId>,
    world: &Gd<World3D>,
    sweep: &Sweep<Vector3>,
) -> TargetData {
    let Some(mut space) = world.clone().get_direct_space_state() else {
        return TargetData::new();
    };
    let mut shape = SphereShape3D::new_gd();
    shape.set_radius(sweep.radius.max(0.0));
    let mut query = PhysicsShapeQueryParameters3D::new_gd();
    query.set_shape(&shape);
    query.set_transform(Transform3D::new(Basis::IDENTITY, sweep.center));
    query.set_collision_mask(sweep.mask);
    query.set_collide_with_bodies(sweep.bodies);
    query.set_collide_with_areas(sweep.areas);
    let hits = space
        .intersect_shape_ex(&query)
        .max_results(bounded(sweep.most))
        .done();
    let found = hits
        .iter_shared()
        .filter_map(|hit| struck(&hit, |_| None))
        .collect();
    take_sweep(source, sweep.filter.as_ref(), found)
}

/// Whether the filter accepts one body.
pub(crate) fn accepts(source: Option<EntityId>, filter: &TargetFilter, node: &Gd<Node>) -> bool {
    let held = candidates(vec![Struck {
        node: node.clone(),
        place: None,
    }]);
    verdicts(source, Some(filter), &held)
        .first()
        .is_some_and(|held| *held)
}
