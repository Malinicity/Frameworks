//! Where an aim is taken from, and what a server accepts of one a client
//! sent. The state of choosing is the core's `TargetProvider`.

use super::request::{Ray, Sweep};
use super::service::{accepts, overlap_2d, overlap_3d, raycast_2d, raycast_3d};
use crate::{AbilitySystemComponent, node_of, with_world};
use gas_core::identity::EntityId;
use gas_core::signals::{Place, TargetData, TargetHit};
use gas_core::targeting::{Confirmation, ProviderState, TargetProvider};
use godot::classes::{Node2D, Node3D, World2D, World3D};
use godot::prelude::*;

/// What an aim looks at.
#[derive(Clone, Debug)]
pub enum Aim {
    Ray2D(Ray<Vector2>),
    Ray3D(Ray<Vector3>),
    Overlap2D(Sweep<Vector2>),
    Overlap3D(Sweep<Vector3>),
    /// A ball that must stay within `max_range` of the avatar; none when zero.
    Radius2D {
        sweep: Sweep<Vector2>,
        max_range: f32,
    },
    Radius3D {
        sweep: Sweep<Vector3>,
        max_range: f32,
    },
    /// The first place a line lands.
    Ground {
        ray: Ray<Vector3>,
        max_range: f32,
    },
    /// A place named by the player.
    Placement {
        position: Vector3,
        normal: Vector3,
        max_range: f32,
    },
}

pub struct Aimer {
    provider: TargetProvider,
    /// Change it between previews to aim elsewhere.
    pub aim: Aim,
    source: Gd<AbilitySystemComponent>,
    landed: Option<Vector3>,
}

fn space(position: Vector3, normal: Vector3) -> Place {
    Place::Space {
        position: [position.x, position.y, position.z],
        normal: [normal.x, normal.y, normal.z],
    }
}

fn spot(place: &Place) -> Vector3 {
    let [x, y, z] = place.position();
    Vector3::new(x, y, z)
}

impl Aimer {
    pub fn new(source: Gd<AbilitySystemComponent>, confirmation: Confirmation, aim: Aim) -> Self {
        Self {
            provider: TargetProvider::new(confirmation),
            aim,
            source,
            landed: None,
        }
    }

    pub fn state(&self) -> ProviderState {
        self.provider.state()
    }

    pub fn previewed(&self) -> &TargetData {
        self.provider.previewed()
    }

    pub fn is_choosing(&self) -> bool {
        self.provider.is_choosing()
    }

    /// Where the last ground trace landed, if it did.
    pub fn landed(&self) -> Option<Vector3> {
        self.landed
    }

    pub fn begin(&mut self) {
        self.provider.begin();
    }

    /// Aim again. What is taken when an instant aim confirms, else the preview.
    pub fn update_preview(&mut self) -> TargetData {
        if !self.provider.is_choosing() {
            return TargetData::new();
        }
        let aimed = self.aim_now();
        match self.provider.preview(aimed) {
            Some(taken) => taken,
            None => self.provider.previewed().clone(),
        }
    }

    pub fn confirm(&mut self) -> Option<TargetData> {
        self.provider.confirm()
    }

    pub fn cancel(&mut self) -> bool {
        self.provider.cancel()
    }

    /// Whether the node the aim is taken from is still there. Without it
    /// there is no avatar to hold a range from, so nothing is aimed or taken.
    fn has_source(&self) -> bool {
        self.source.is_instance_valid()
    }

    fn entity(&self) -> Option<EntityId> {
        self.has_source().then(|| self.source.bind().entity())?
    }

    fn avatar(&self) -> Option<Gd<Node>> {
        let entity = self.entity()?;
        let actor = with_world(|world| world.effect_target(entity)).ok()?;
        node_of(actor)
    }

    fn world_3d(&self) -> Option<Gd<World3D>> {
        self.avatar()?.try_cast::<Node3D>().ok()?.get_world_3d()
    }

    fn world_2d(&self) -> Option<Gd<World2D>> {
        self.avatar()?.try_cast::<Node2D>().ok()?.get_world_2d()
    }

    fn within_3d(&self, spot: Vector3, max_range: f32) -> bool {
        if max_range <= 0.0 {
            return true;
        }
        match self
            .avatar()
            .and_then(|body| body.try_cast::<Node3D>().ok())
        {
            Some(from) => from.get_global_position().distance_to(spot) <= max_range,
            None => true,
        }
    }

    fn within_2d(&self, spot: Vector2, max_range: f32) -> bool {
        if max_range <= 0.0 {
            return true;
        }
        match self
            .avatar()
            .and_then(|body| body.try_cast::<Node2D>().ok())
        {
            Some(from) => from.get_global_position().distance_to(spot) <= max_range,
            None => true,
        }
    }

    fn aim_now(&mut self) -> TargetData {
        let source = self.entity();
        self.landed = None;
        if !self.has_source() {
            return TargetData::new();
        }
        match self.aim.clone() {
            Aim::Ray2D(ray) => self
                .world_2d()
                .map_or_else(TargetData::new, |world| raycast_2d(source, &world, &ray)),
            Aim::Ray3D(ray) => self
                .world_3d()
                .map_or_else(TargetData::new, |world| raycast_3d(source, &world, &ray)),
            Aim::Overlap2D(sweep) => self
                .world_2d()
                .map_or_else(TargetData::new, |world| overlap_2d(source, &world, &sweep)),
            Aim::Overlap3D(sweep) => self
                .world_3d()
                .map_or_else(TargetData::new, |world| overlap_3d(source, &world, &sweep)),
            Aim::Radius2D { sweep, max_range } => {
                match self
                    .world_2d()
                    .filter(|_| self.within_2d(sweep.center, max_range))
                {
                    Some(world) => overlap_2d(source, &world, &sweep),
                    None => TargetData::new(),
                }
            }
            Aim::Radius3D { sweep, max_range } => {
                match self
                    .world_3d()
                    .filter(|_| self.within_3d(sweep.center, max_range))
                {
                    Some(world) => overlap_3d(source, &world, &sweep),
                    None => TargetData::new(),
                }
            }
            Aim::Ground { ray, max_range } => self.ground(source, &ray, max_range),
            Aim::Placement {
                position,
                normal,
                max_range,
            } => {
                let mut found = TargetData::new();
                if self.within_3d(position, max_range) {
                    found.push(TargetHit::place(space(position, normal)));
                }
                found
            }
        }
    }

    fn ground(
        &mut self,
        source: Option<EntityId>,
        ray: &Ray<Vector3>,
        max_range: f32,
    ) -> TargetData {
        let mut found = TargetData::new();
        let Some(world) = self.world_3d() else {
            return found;
        };
        let struck = raycast_3d(source, &world, ray);
        let landing = struck
            .hits()
            .iter()
            .filter_map(|hit| hit.place)
            .find(|place| self.within_3d(spot(place), max_range));
        if let Some(place) = landing {
            self.landed = Some(spot(&place));
            found.push(TargetHit::place(place));
        }
        found
    }

    fn alive(checking: EntityId) -> bool {
        with_world(|world| world.contains(checking)) == Ok(true)
    }

    /// Whether the server accepts an aim a client sent for `checking`.
    pub fn validate(&self, data: &TargetData, checking: EntityId) -> bool {
        if !self.has_source() || !Self::alive(checking) {
            return false;
        }
        match &self.aim {
            Aim::Ground { max_range, .. } | Aim::Placement { max_range, .. } => {
                self.place_valid(data, *max_range)
            }
            Aim::Radius2D { sweep, max_range } => {
                sweep.radius > 0.0
                    && self.within_2d(sweep.center, *max_range)
                    && self.bodies_valid(data, checking, sweep.filter.as_ref(), |node| {
                        let flat = node.clone().try_cast::<Node2D>().ok()?;
                        Some(flat.get_global_position().distance_to(sweep.center) <= sweep.radius)
                    })
            }
            Aim::Radius3D { sweep, max_range } => {
                sweep.radius > 0.0
                    && self.within_3d(sweep.center, *max_range)
                    && self.bodies_valid(data, checking, sweep.filter.as_ref(), |node| {
                        let body = node.clone().try_cast::<Node3D>().ok()?;
                        Some(body.get_global_position().distance_to(sweep.center) <= sweep.radius)
                    })
            }
            _ => data.has_targets() && self.bodies_valid(data, checking, None, |_| Some(true)),
        }
    }

    /// One place and nobody on it, within range.
    fn place_valid(&self, data: &TargetData, max_range: f32) -> bool {
        if data.has_targets() {
            return false;
        }
        match data.hits() {
            [hit] => hit
                .place
                .is_some_and(|place| self.within_3d(spot(&place), max_range)),
            _ => false,
        }
    }

    /// Every body is still there, passes the filter and is where the aim
    /// says; a body that is not spatial is not placed.
    fn bodies_valid(
        &self,
        data: &TargetData,
        checking: EntityId,
        filter: Option<&gas_core::targeting::TargetFilter>,
        placed: impl Fn(&Gd<Node>) -> Option<bool>,
    ) -> bool {
        data.colliders().all(|(actor, _)| {
            let Some(node) = node_of(actor) else {
                return false;
            };
            if filter.is_some_and(|filter| !accepts(Some(checking), filter, &node)) {
                return false;
            }
            placed(&node).is_none_or(|fits| fits)
        })
    }
}
