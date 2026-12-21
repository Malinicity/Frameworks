use crate::identity::EntityId;
use crate::tags::{Match, TagId};
use crate::world::World;

/// Which candidates an aim keeps.
#[derive(Clone, Debug)]
pub struct TargetFilter {
    pub required: Vec<TagId>,
    pub blocked: Vec<TagId>,
    pub exclude_source: bool,
    /// Read by the providers that collect many; zero is no limit.
    pub max_targets: usize,
}

impl Default for TargetFilter {
    fn default() -> Self {
        Self {
            required: Vec::new(),
            blocked: Vec::new(),
            exclude_source: true,
            max_targets: 0,
        }
    }
}

impl TargetFilter {
    /// Judge a candidate: an entity, or a body that names its `own` tags.
    pub fn accepts(
        &self,
        world: &World,
        source: Option<EntityId>,
        candidate: Option<EntityId>,
        own: &[TagId],
    ) -> bool {
        let held = candidate.and_then(|entity| world.tags(entity));
        if held.is_none() && own.is_empty() {
            return false;
        }
        if self.exclude_source && candidate.is_some() && candidate == source {
            return false;
        }
        let carries = |tag: &TagId| {
            own.contains(tag) || held.is_some_and(|tags| tags.has(*tag, Match::Exact))
        };
        self.required.iter().all(carries) && !self.blocked.iter().any(carries)
    }
}
