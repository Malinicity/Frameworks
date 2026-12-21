use crate::effects::{Actor, ApplicationResult};
use crate::identity::EntityId;

/// What became of applying to an aim. Kept by the caller and reused.
#[derive(Debug, Default)]
pub struct TargetReport {
    /// Bodies the aim held.
    pub attempted: usize,
    pub applied: Vec<EntityId>,
    /// Refused by the ability's target tags or by the application.
    pub rejected: Vec<EntityId>,
    /// Bodies with no living entity.
    pub missing: Vec<Actor>,
    pub applications: Vec<(EntityId, ApplicationResult)>,
}

impl TargetReport {
    pub fn applied_count(&self) -> usize {
        self.applied.len()
    }

    /// The aim held nobody at all.
    pub fn no_targets(&self) -> bool {
        self.attempted == 0
    }

    pub(crate) fn clear(&mut self) {
        self.attempted = 0;
        self.applied.clear();
        self.rejected.clear();
        self.missing.clear();
        self.applications.clear();
    }

    pub(crate) fn reached(&self, entity: EntityId) -> bool {
        self.applications.iter().any(|entry| entry.0 == entity) || self.rejected.contains(&entity)
    }
}
