//! What an aim holds: the hits, each with the body it met and where.

use super::Actor;
use crate::identity::EntityId;

/// Where a hit landed, in the single precision of the engine's vectors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Place {
    Plane {
        position: [f32; 2],
        normal: [f32; 2],
    },
    Space {
        position: [f32; 3],
        normal: [f32; 3],
    },
}

impl Place {
    /// The position, on the ground plane for a flat world.
    pub fn position(&self) -> [f32; 3] {
        match *self {
            Self::Plane { position, .. } => [position[0], position[1], 0.0],
            Self::Space { position, .. } => position,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TargetHit {
    /// The body that was met; none for a bare place.
    pub collider: Option<Actor>,
    /// The entity that body belongs to.
    pub entity: Option<EntityId>,
    pub place: Option<Place>,
}

impl TargetHit {
    /// A hit on an entity that is its own body.
    pub fn on(entity: EntityId) -> Self {
        Self {
            collider: Some(Actor::Entity(entity)),
            entity: Some(entity),
            place: None,
        }
    }

    /// A hit on a body of the host.
    pub fn body(object: u64, entity: Option<EntityId>) -> Self {
        Self {
            collider: Some(Actor::Object(object)),
            entity,
            place: None,
        }
    }

    pub fn place(place: Place) -> Self {
        Self {
            collider: None,
            entity: None,
            place: Some(place),
        }
    }

    pub fn at(mut self, place: Place) -> Self {
        self.place = Some(place);
        self
    }
}

/// The hits of one aim, in the order they were added.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TargetData {
    hits: Vec<TargetHit>,
}

impl TargetData {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push(&mut self, hit: TargetHit) {
        self.hits.push(hit);
    }

    pub fn hits(&self) -> &[TargetHit] {
        &self.hits
    }

    /// Each body once, with the entity it belongs to.
    pub fn colliders(&self) -> impl Iterator<Item = (Actor, Option<EntityId>)> + '_ {
        self.hits.iter().enumerate().filter_map(|(index, hit)| {
            let collider = hit.collider?;
            let seen = self
                .hits
                .iter()
                .take(index)
                .any(|earlier| earlier.collider == Some(collider));
            (!seen).then_some((collider, hit.entity))
        })
    }

    pub fn first_hit_for(&self, collider: Actor) -> Option<&TargetHit> {
        self.hits.iter().find(|hit| hit.collider == Some(collider))
    }

    /// The aim as one target is told it: its own hits and nobody else's.
    pub fn only(&self, collider: Actor) -> Self {
        let mut told = Self::default();
        told.keep_only(self, collider);
        told
    }

    /// Hold [`TargetData::only`] of `aim`, in the room this one has.
    pub(crate) fn keep_only(&mut self, aim: &Self, collider: Actor) {
        let own = aim.hits.iter().filter(|hit| hit.collider == Some(collider));
        self.hits.clear();
        self.hits.extend(own.copied());
    }

    pub fn has_targets(&self) -> bool {
        self.hits.iter().any(|hit| hit.collider.is_some())
    }

    /// Whether it holds a place with nobody on it.
    pub fn has_locations(&self) -> bool {
        self.hits
            .iter()
            .any(|hit| hit.collider.is_none() && hit.place.is_some())
    }

    pub fn remove(&mut self, collider: Actor) {
        self.hits.retain(|hit| hit.collider != Some(collider));
    }

    pub fn clear(&mut self) {
        self.hits.clear();
    }
}
