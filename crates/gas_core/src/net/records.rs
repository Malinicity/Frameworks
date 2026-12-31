//! A cue, an event and an aim as they travel, with entities named by number.

use super::NetEntityId;
use crate::identity::DefinitionId;
use crate::signals::Place;
use std::rc::Rc;

#[derive(Clone, Debug, PartialEq)]
pub struct CueWire {
    pub tag: Rc<str>,
    /// The registered tag that answered, when it is not the one executed.
    pub matched: Option<Rc<str>>,
    pub instigator: Option<NetEntityId>,
    pub target: Option<NetEntityId>,
    pub source: Option<NetEntityId>,
    pub causer: Option<NetEntityId>,
    pub raw_magnitude: f64,
    pub normalized_magnitude: f64,
    pub effect_level: f64,
    pub ability_level: f64,
    pub stacks: i64,
    pub source_tags: Vec<Rc<str>>,
    pub target_tags: Vec<Rc<str>>,
    pub location: Option<[f32; 3]>,
    pub normal: Option<[f32; 3]>,
}

impl CueWire {
    pub fn new(tag: Rc<str>) -> Self {
        Self {
            tag,
            matched: None,
            instigator: None,
            target: None,
            source: None,
            causer: None,
            raw_magnitude: 0.0,
            normalized_magnitude: 0.0,
            effect_level: 0.0,
            ability_level: 0.0,
            stacks: 1,
            source_tags: Vec::new(),
            target_tags: Vec::new(),
            location: None,
            normal: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct EventWire {
    pub tag: Rc<str>,
    pub instigator: Option<NetEntityId>,
    pub target: Option<NetEntityId>,
    /// The two optional objects of an event.
    pub definitions: [Option<DefinitionId>; 2],
    pub magnitude: f64,
    pub instigator_tags: Vec<Rc<str>>,
    pub target_tags: Vec<Rc<str>>,
}

impl EventWire {
    pub fn new(tag: Rc<str>) -> Self {
        Self {
            tag,
            instigator: None,
            target: None,
            definitions: [None, None],
            magnitude: 0.0,
            instigator_tags: Vec::new(),
            target_tags: Vec::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NetHit {
    pub entity: Option<NetEntityId>,
    pub place: Option<Place>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct NetAim {
    pub hits: Vec<NetHit>,
}
