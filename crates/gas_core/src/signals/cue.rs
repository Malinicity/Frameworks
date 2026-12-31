use super::{Actor, TargetHit};
use crate::identity::{EffectHandle, EntityId};
use crate::tags::TagId;
use crate::values::is_equal_approx;

/// What a cue is told. The entities are handles, never engine objects.
#[derive(Clone, Debug, PartialEq)]
pub struct CueParams {
    pub tag: TagId,
    pub matched_tag: Option<TagId>,
    pub instigator: Option<Actor>,
    pub target: Option<EntityId>,
    pub causer: Option<Actor>,
    pub source_object: Option<Actor>,
    /// The hit of the aim that reached the target.
    pub hit: Option<TargetHit>,
    pub magnitude: f64,
    pub raw_magnitude: f64,
    pub normalized_magnitude: f64,
    pub effect_level: f64,
    pub ability_level: f64,
    pub source_tags: Vec<TagId>,
    pub target_tags: Vec<TagId>,
    pub stack_count: u32,
    /// In the single precision of the engine's vectors.
    pub location: Option<[f32; 3]>,
    /// The way the surface at `location` faces.
    pub normal: Option<[f32; 3]>,
    pub effect: Option<EffectHandle>,
}

impl CueParams {
    pub fn new(tag: TagId) -> Self {
        Self {
            tag,
            matched_tag: None,
            instigator: None,
            target: None,
            causer: None,
            source_object: None,
            hit: None,
            magnitude: 0.0,
            raw_magnitude: 0.0,
            normalized_magnitude: 0.0,
            effect_level: 0.0,
            ability_level: 0.0,
            source_tags: Vec::new(),
            target_tags: Vec::new(),
            stack_count: 1,
            location: None,
            normal: None,
            effect: None,
        }
    }

    pub fn for_target(
        tag: TagId,
        instigator: Option<Actor>,
        target: Option<EntityId>,
        magnitude: f64,
    ) -> Self {
        let mut params = Self::new(tag);
        params.instigator = instigator;
        params.target = target;
        params.set_magnitude(magnitude, 0.0, 1.0);
        params
    }

    /// Normalize against a range; an empty range is a full effect.
    pub fn set_magnitude(&mut self, measured: f64, low: f64, high: f64) {
        self.raw_magnitude = measured;
        self.magnitude = measured;
        self.normalized_magnitude = if is_equal_approx(low, high) {
            1.0
        } else {
            ((measured - low) / (high - low)).clamp(0.0, 1.0)
        };
    }

    pub fn at(mut self, location: [f32; 3]) -> Self {
        self.location = Some(location);
        self
    }
}
