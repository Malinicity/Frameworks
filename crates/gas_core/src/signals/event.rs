use super::{EffectContext, TargetData};
use crate::identity::EntityId;
use crate::tags::TagId;
use std::rc::Rc;

/// A gameplay event. Cloning it detaches the copy from the sender.
#[derive(Clone, Debug, PartialEq)]
pub struct EventData {
    pub tag: TagId,
    pub instigator: Option<EntityId>,
    pub target: Option<EntityId>,
    /// The context of the effect that sent it, when one did.
    pub context: Option<EffectContext>,
    pub magnitude: f64,
    /// The tags as they were when captured; none means not captured.
    pub instigator_tags: Option<Vec<TagId>>,
    pub target_tags: Option<Vec<TagId>>,
    /// The aim the event speaks of.
    pub target_data: Option<Rc<TargetData>>,
    /// Who raised it, when the raiser wants to recognise its own events and
    /// not react to them again. Local: it is not sent over the network.
    pub origin: Option<Origin>,
}

/// A marker a system puts on the events it raises.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct Origin(pub u32);

impl EventData {
    pub fn new(tag: TagId) -> Self {
        Self {
            tag,
            instigator: None,
            target: None,
            context: None,
            magnitude: 0.0,
            instigator_tags: None,
            target_tags: None,
            target_data: None,
            origin: None,
        }
    }
}
