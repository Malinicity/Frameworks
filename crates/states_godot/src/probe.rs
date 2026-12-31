//! The engine behind the probe of the query runtime: rays and room in the
//! physics of a world, ways over its navigation map, and the nodes of a group as
//! targets.

use crate::maps::Maps;
use godot::classes::{
    CircleShape2D, CollisionObject2D, CollisionObject3D, NavigationServer2D, NavigationServer3D,
    Node, Node2D, Node3D, PhysicsRayQueryParameters2D, PhysicsRayQueryParameters3D,
    PhysicsShapeQueryParameters2D, PhysicsShapeQueryParameters3D, SphereShape3D, World2D, World3D,
};
use godot::prelude::*;
use states_core::query::{MAX_TARGETS, Probe, Unavailable};

/// Unreal projects onto the navigation mesh within 10 cm to the side and
/// 10.24 m up or down.
const ASIDE: f32 = 0.1;
const HEIGHT: f32 = 10.24;
/// The same side margin in a flat world, in its units.
const ASIDE_FLAT: f32 = 10.0;
/// Room is asked just above the ground, not inside it.
const SKIN: f32 = 0.05;

/// Who one request is for: the node its tree acts for, and what it is about.
pub(crate) struct Place {
    pub(crate) actor: Gd<Node>,
    pub(crate) group: StringName,
    pub(crate) volume: bool,
}

/// The actor in the world its kind of query reads.
enum Stand {
    Volume(Gd<Node3D>, Gd<World3D>),
    Plane(Gd<Node2D>, Gd<World2D>),
}

impl Place {
    /// The nearest node of the actor or above it that has a place in the world.
    pub(crate) fn body(from: Gd<Node>, volume: bool) -> Option<Gd<Node>> {
        let mut at = Some(from);
        while let Some(node) = at {
            let placed = if volume {
                node.clone().try_cast::<Node3D>().is_ok()
            } else {
                node.clone().try_cast::<Node2D>().is_ok()
            };
            if placed {
                return Some(node);
            }
            at = node.get_parent();
        }
        None
    }

    fn stand(&self) -> Option<Stand> {
        if !self.actor.is_instance_valid() || !self.actor.is_inside_tree() {
            return None;
        }
        if self.volume {
            let node = self.actor.clone().try_cast::<Node3D>().ok()?;
            let world = node.get_world_3d()?;
            Some(Stand::Volume(node, world))
        } else {
            let node = self.actor.clone().try_cast::<Node2D>().ok()?;
            let world = node.get_world_2d()?;
            Some(Stand::Plane(node, world))
        }
    }

    /// Where the actor is and where it faces on the ground.
    pub(crate) fn facing(&self) -> Option<([f64; 3], f64)> {
        Some(match self.stand()? {
            Stand::Volume(node, _) => {
                let held = node.get_global_transform();
                let ahead = -held.basis.col_c();
                let yaw = f64::from(ahead.z).atan2(f64::from(ahead.x));
                (spot(held.origin), yaw)
            }
            Stand::Plane(node, _) => {
                let yaw = f64::from(node.get_global_rotation());
                (flat_spot(node.get_global_position()), yaw)
            }
        })
    }

    /// The nodes of the group in the actor's world, but the actor, in an order
    /// that does not change from run to run.
    pub(crate) fn others(&self, into: &mut Vec<(i64, [f64; 3])>) {
        into.clear();
        let Some(stand) = self.stand() else {
            return;
        };
        if self.group.is_empty() {
            return;
        }
        let tree = self.actor.get_tree();
        for node in tree.clone().get_nodes_in_group(&self.group).iter_shared() {
            if node == self.actor {
                continue;
            }
            let id = node.instance_id().to_i64();
            let at = match &stand {
                Stand::Volume(_, world) => node
                    .try_cast::<Node3D>()
                    .ok()
                    .filter(|node| node.get_world_3d().as_ref() == Some(world))
                    .map(|node| spot(node.get_global_position())),
                Stand::Plane(_, world) => node
                    .try_cast::<Node2D>()
                    .ok()
                    .filter(|node| node.get_world_2d().as_ref() == Some(world))
                    .map(|node| flat_spot(node.get_global_position())),
            };
            if let Some(at) = at {
                into.push((id, at));
            }
        }
        into.sort_unstable_by_key(|held| held.0);
    }
}

/// Where the body of `from` stands: that of the nearest node of it or above it
/// with a place, in either kind of world. None without one in the scene tree.
pub(crate) fn position_of(from: Gd<Node>) -> Option<[f64; 3]> {
    let mut at = Some(from).filter(|node| node.is_inside_tree());
    while let Some(node) = at {
        let other = match node.try_cast::<Node3D>() {
            Ok(solid) => return Some(spot(solid.get_global_position())),
            Err(other) => other,
        };
        at = match other.try_cast::<Node2D>() {
            Ok(flat) => return Some(flat_spot(flat.get_global_position())),
            Err(other) => other.get_parent(),
        };
    }
    None
}

fn spot(at: Vector3) -> [f64; 3] {
    [f64::from(at.x), f64::from(at.y), f64::from(at.z)]
}

fn flat_spot(at: Vector2) -> [f64; 3] {
    [f64::from(at.x), f64::from(at.y), 0.0]
}

/// The engine holds single precision places.
fn vector([x, y, z]: [f64; 3]) -> Vector3 {
    Vector3::new(x as f32, y as f32, z as f32)
}

fn flat([x, y, _]: [f64; 3]) -> Vector2 {
    Vector2::new(x as f32, y as f32)
}

/// What the engine is asked with, made once.
pub(crate) struct Asking {
    ray: Gd<PhysicsRayQueryParameters3D>,
    room: Gd<PhysicsShapeQueryParameters3D>,
    ball: Gd<SphereShape3D>,
    flat_ray: Gd<PhysicsRayQueryParameters2D>,
    flat_room: Gd<PhysicsShapeQueryParameters2D>,
    disc: Gd<CircleShape2D>,
    found: Vec<(i64, [f64; 3])>,
    maps: Maps,
}

impl Asking {
    pub(crate) fn new() -> Self {
        let ball = SphereShape3D::new_gd();
        let mut room = PhysicsShapeQueryParameters3D::new_gd();
        room.set_shape(&ball);
        let disc = CircleShape2D::new_gd();
        let mut flat_room = PhysicsShapeQueryParameters2D::new_gd();
        flat_room.set_shape(&disc);
        Self {
            ray: PhysicsRayQueryParameters3D::new_gd(),
            room,
            ball,
            flat_ray: PhysicsRayQueryParameters2D::new_gd(),
            flat_room,
            disc,
            found: Vec::with_capacity(MAX_TARGETS),
            maps: Maps::default(),
        }
    }
}

/// The engine as the probe of one step, serving one request at a time.
pub(crate) struct Stage<'a> {
    pub(crate) asking: &'a mut Asking,
    pub(crate) places: &'a [(u64, &'static str, Place)],
    current: Option<(&'a Place, Stand)>,
}

impl<'a> Stage<'a> {
    pub(crate) fn new(asking: &'a mut Asking, places: &'a [(u64, &'static str, Place)]) -> Self {
        Self {
            asking,
            places,
            current: None,
        }
    }

    fn navigation(&mut self) -> Result<&Stand, Unavailable> {
        let (_, stand) = self.current.as_ref().ok_or(Unavailable::Navigation)?;
        let made = match stand {
            Stand::Volume(_, world) => self.asking.maps.made_3d(world.get_navigation_map(), ASIDE),
            Stand::Plane(_, world) => self
                .asking
                .maps
                .made_2d(world.get_navigation_map(), ASIDE_FLAT),
        };
        // A map still being made says nothing about where one can walk.
        made.then_some(stand).ok_or(Unavailable::NotYet)
    }
}

impl Probe for Stage<'_> {
    fn serve(&mut self, owner: u64, query: &'static str) {
        let place = self
            .places
            .iter()
            .find(|held| (held.0, held.1) == (owner, query));
        self.current = place.and_then(|(.., place)| Some((place, place.stand()?)));
        let Some((_, stand)) = &self.current else {
            return;
        };
        // Its own body neither hides a point nor takes the room of one.
        let mut mine = Array::<Rid>::new();
        match stand {
            Stand::Volume(node, _) => {
                if let Ok(body) = node.clone().try_cast::<CollisionObject3D>() {
                    mine.push(body.get_rid());
                }
                self.asking.ray.set_exclude(&mine);
                self.asking.room.set_exclude(&mine);
            }
            Stand::Plane(node, _) => {
                if let Ok(body) = node.clone().try_cast::<CollisionObject2D>() {
                    mine.push(body.get_rid());
                }
                self.asking.flat_ray.set_exclude(&mine);
                self.asking.flat_room.set_exclude(&mine);
            }
        }
    }

    fn visible(&mut self, mask: u32, from: [f64; 3], to: [f64; 3]) -> Result<bool, Unavailable> {
        let (_, stand) = self.current.as_ref().ok_or(Unavailable::Physics)?;
        match stand {
            Stand::Volume(_, world) => {
                let mut space = world
                    .clone()
                    .get_direct_space_state()
                    .ok_or(Unavailable::Physics)?;
                self.asking.ray.set_from(vector(from));
                self.asking.ray.set_to(vector(to));
                self.asking.ray.set_collision_mask(mask);
                Ok(space.intersect_ray(&self.asking.ray).is_empty())
            }
            Stand::Plane(_, world) => {
                let mut space = world
                    .clone()
                    .get_direct_space_state()
                    .ok_or(Unavailable::Physics)?;
                self.asking.flat_ray.set_from(flat(from));
                self.asking.flat_ray.set_to(flat(to));
                self.asking.flat_ray.set_collision_mask(mask);
                Ok(space.intersect_ray(&self.asking.flat_ray).is_empty())
            }
        }
    }

    fn overlaps(&mut self, mask: u32, at: [f64; 3], radius: f64) -> Result<bool, Unavailable> {
        let (_, stand) = self.current.as_ref().ok_or(Unavailable::Physics)?;
        let radius = radius as f32;
        match stand {
            Stand::Volume(_, world) => {
                let mut space = world
                    .clone()
                    .get_direct_space_state()
                    .ok_or(Unavailable::Physics)?;
                let center = vector(at) + Vector3::new(0.0, radius + SKIN, 0.0);
                self.asking.ball.set_radius(radius);
                let held = Transform3D::new(Basis::IDENTITY, center);
                self.asking.room.set_transform(held);
                self.asking.room.set_collision_mask(mask);
                let hits = space.intersect_shape_ex(&self.asking.room);
                Ok(!hits.max_results(1).done().is_empty())
            }
            Stand::Plane(_, world) => {
                let mut space = world
                    .clone()
                    .get_direct_space_state()
                    .ok_or(Unavailable::Physics)?;
                self.asking.disc.set_radius(radius);
                let held = Transform2D::from_angle_origin(0.0, flat(at));
                self.asking.flat_room.set_transform(held);
                self.asking.flat_room.set_collision_mask(mask);
                let hits = space.intersect_shape_ex(&self.asking.flat_room);
                Ok(!hits.max_results(1).done().is_empty())
            }
        }
    }

    fn project(&mut self, at: [f64; 3]) -> Result<Option<[f64; 3]>, Unavailable> {
        Ok(match self.navigation()? {
            Stand::Volume(_, world) => {
                let map = world.get_navigation_map();
                let from = vector(at);
                let near = NavigationServer3D::singleton().map_get_closest_point(map, from);
                let aside = Vector2::new(near.x - from.x, near.z - from.z).length();
                let within = aside <= ASIDE && (near.y - from.y).abs() <= HEIGHT;
                within.then(|| spot(near))
            }
            Stand::Plane(_, world) => {
                let map = world.get_navigation_map();
                let from = flat(at);
                let near = NavigationServer2D::singleton().map_get_closest_point(map, from);
                (near.distance_to(from) <= ASIDE_FLAT).then(|| flat_spot(near))
            }
        })
    }

    fn path_cost(&mut self, from: [f64; 3], to: [f64; 3]) -> Result<Option<f64>, Unavailable> {
        Ok(match self.navigation()? {
            Stand::Volume(_, world) => {
                let map = world.get_navigation_map();
                let goal = vector(to);
                let mut server = NavigationServer3D::singleton();
                let way = server.map_get_path(map, vector(from), goal, true);
                let way = way.as_slice();
                // A way that stops short does not get there.
                let there = way.last().is_some_and(|end| {
                    Vector2::new(end.x - goal.x, end.z - goal.z).length() <= ASIDE
                });
                let length = way.windows(2).map(|pair| match pair {
                    [a, b] => f64::from(a.distance_to(*b)),
                    _ => 0.0,
                });
                there.then(|| length.sum())
            }
            Stand::Plane(_, world) => {
                let map = world.get_navigation_map();
                let goal = flat(to);
                let mut server = NavigationServer2D::singleton();
                let way = server.map_get_path(map, flat(from), goal, true);
                let way = way.as_slice();
                let there = way
                    .last()
                    .is_some_and(|end| end.distance_to(goal) <= ASIDE_FLAT);
                let length = way.windows(2).map(|pair| match pair {
                    [a, b] => f64::from(a.distance_to(*b)),
                    _ => 0.0,
                });
                there.then(|| length.sum())
            }
        })
    }

    fn targets(&mut self, found: &mut [[f64; 3]]) -> Result<usize, Unavailable> {
        let (place, _) = self.current.as_ref().ok_or(Unavailable::Targets)?;
        place.others(&mut self.asking.found);
        for (into, (_, at)) in found.iter_mut().zip(&self.asking.found) {
            *into = *at;
        }
        Ok(self.asking.found.len())
    }

    /// The instances of the nodes `targets` just found.
    fn target_ids(&mut self, ids: &mut [i64]) -> usize {
        for (into, (id, _)) in ids.iter_mut().zip(&self.asking.found) {
            *into = *id;
        }
        self.asking.found.len().min(ids.len())
    }
}

/// The member of the group nearest to the asker, the first of those as near.
pub(crate) fn nearest(
    place: &Place,
    from: [f64; 3],
    found: &mut Vec<(i64, [f64; 3])>,
) -> Option<[f64; 3]> {
    place.others(found);
    let apart = |at: &[f64; 3]| states_core::query::distance(from, *at);
    let near = found
        .iter()
        .min_by(|a, b| apart(&a.1).total_cmp(&apart(&b.1)));
    near.map(|held| held.1)
}
