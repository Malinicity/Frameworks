//! A spec made ready to be sent later: what it reads of its source is read
//! when it is made, not when it arrives.

use super::World;
use crate::effects::{EffectDefinition, EffectSpec};
use crate::identity::EntityId;
use std::rc::Rc;

impl World {
    /// A spec of `definition` as `source` sends it now: the source's tags and
    /// every snapshot of its attributes are taken here, so that an application
    /// made later reads them as they were, whatever became of the source.
    /// What the effect reads of a target is read at each application.
    ///
    /// None when the source is gone or one of those snapshots cannot be taken:
    /// such a spec would read the source when it arrives.
    pub fn make_outgoing_spec(
        &mut self,
        source: EntityId,
        definition: &Rc<EffectDefinition>,
        level: f64,
    ) -> Option<EffectSpec> {
        self.entity(source)?;
        let mut spec = self.make_spec(Some(source), definition, level);
        self.prepare_captures(&mut spec).then_some(spec)
    }
}
