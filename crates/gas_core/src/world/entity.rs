//! What a world holds for one entity, and what it takes to make one.

use super::ability::Abilities;
use super::command::Commands;
use super::cues::ActiveCue;
use super::{ActorInfo, Listener, TagRelationship, standard};
use crate::attributes::{AttributeError, Attributes, Profile, SetDefinition, SetId};
use crate::effects::{ActiveEffect, ExecuteRules};
use crate::identity::{AttributeId, EffectHandle, EntityId, Handles};
use crate::tags::{TagCounts, TagId};
use std::rc::Rc;

#[cfg(test)]
#[path = "entity_scans.rs"]
mod scans;

/// Capacities declared up front. Going past one is a refusal that changes
/// nothing.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    pub entities: u32,
    /// Different tags one entity holds.
    pub tags: u32,
    pub attributes: u16,
    /// Modifiers of all the active effects of one entity.
    pub modifiers: u16,
    pub effects: u16,
    /// Abilities one entity is granted.
    pub abilities: u16,
    /// Runs one ability may have at once.
    pub instances: u16,
    /// Tasks one entity waits on at once.
    pub tasks: u16,
    /// Commands queued for one entity.
    pub commands: u16,
    /// Commit receipts, cost checks and cost previews the world keeps room for, this many of
    /// each. One counts while anyone holds it, or what it charged.
    pub receipts: u16,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            entities: standard::ENTITIES,
            tags: standard::TAGS,
            attributes: standard::ATTRIBUTES,
            modifiers: standard::MODIFIERS,
            effects: standard::EFFECTS,
            abilities: standard::ABILITIES,
            instances: standard::INSTANCES,
            tasks: standard::TASKS,
            commands: standard::COMMANDS,
            receipts: standard::RECEIPTS,
        }
    }
}

/// A set an entity takes, with what it says about executions.
#[derive(Clone, Debug)]
pub struct SetSetup {
    pub definition: SetDefinition,
    pub execute: Option<Rc<dyn ExecuteRules>>,
}

impl From<SetDefinition> for SetSetup {
    fn from(definition: SetDefinition) -> Self {
        Self {
            definition,
            execute: None,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct EntitySetup {
    pub sets: Vec<SetSetup>,
    pub tags: Vec<TagId>,
    pub profile: Profile,
    pub suppress_ability_grants: bool,
    /// Input slots whose release says yes or no to the tasks that ask.
    pub confirm_input: Option<u32>,
    pub cancel_input: Option<u32>,
    /// How abilities of this entity block, cancel and require by tag.
    pub relationships: Rc<[TagRelationship]>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpawnError {
    /// The world holds as many entities as were declared.
    Full,
    /// The sets or the tags do not fit the declared capacities.
    Capacity,
    /// A base value is not a number.
    NotFinite(AttributeId),
    /// The values could not be composed as declared.
    Unsettled(AttributeError),
}

/// The clocks of one entity and its share of the catch-up budget.
#[derive(Debug, Default)]
pub(super) struct Schedule {
    pub advancing: bool,
    pub rotation: usize,
    /// Ticks still payable in this update.
    pub remaining: u32,
    pub debt: u64,
    pub paid: u32,
    pub seen: Option<u64>,
    pub reserved: u32,
    pub claimed: Option<u32>,
}

/// Whether requirements have to be judged again, and for what.
#[derive(Debug, Default)]
pub(super) struct Reevaluation {
    /// Mutations in progress; judging waits until none is.
    pub depth: u32,
    pub running: bool,
    pub dirty: bool,
    pub all: bool,
    pub tags: Vec<TagId>,
}

pub(super) struct Entity {
    pub tags: TagCounts,
    pub attributes: Attributes,
    pub rules: Vec<(SetId, Rc<dyn ExecuteRules>)>,
    /// In the order they arrived.
    pub effects: Vec<ActiveEffect>,
    /// Where the effects that stack are, by key: derived from `effects`, see `stack_index`.
    pub stacks: Vec<(super::stack_index::StackKey, u16)>,
    /// The positions, in order, of the effects that make their holder immune to others.
    pub immunes: Vec<u16>,
    /// The positions of the effects whose requirements name a tag, by the tag named, and within
    /// one in the order they were filed.
    pub needy: Vec<(TagId, u16)>,
    /// Where each effect stands, by the number of its handle.
    pub places: Vec<(u64, u16)>,
    /// How many modifiers the effects hold together.
    pub held_modifiers: usize,
    pub handles: Handles,
    /// Moves on every cleanup, so that work begun before one stops.
    pub epoch: u64,
    pub orders: u64,
    pub cleaning: bool,
    pub listeners: Vec<(u64, Rc<dyn Listener>)>,
    pub reevaluation: Reevaluation,
    pub schedule: Schedule,
    /// How deep live magnitudes are settling each other.
    pub live_depth: u32,
    pub abilities: Abilities,
    pub commands: Commands,
    pub cues: Vec<ActiveCue>,
    pub cues_suppressed: bool,
    pub actor: ActorInfo,
    pub suppress_grants: bool,
    pub confirm_input: Option<u32>,
    pub cancel_input: Option<u32>,
    pub resetting: bool,
    /// A restore is filling it, through any reset made meanwhile: nothing of it is saved.
    pub loading: bool,
    /// Disposed while it was being reset.
    pub leaving: bool,
}

impl Entity {
    pub fn new(id: EntityId, limits: &Limits) -> Self {
        let effects = usize::from(limits.effects);
        Self {
            tags: TagCounts::with_capacity(limits.tags as usize),
            attributes: Attributes::with_capacity(
                usize::from(limits.attributes),
                usize::from(limits.modifiers),
            ),
            rules: Vec::new(),
            effects: Vec::with_capacity(effects),
            stacks: Vec::with_capacity(effects),
            immunes: Vec::with_capacity(effects),
            needy: Vec::with_capacity(effects),
            places: Vec::with_capacity(effects),
            held_modifiers: 0,
            handles: Handles::new(id),
            epoch: 0,
            orders: 0,
            cleaning: false,
            listeners: Vec::new(),
            reevaluation: Reevaluation::default(),
            schedule: Schedule::default(),
            live_depth: 0,
            abilities: Abilities::with_capacity(usize::from(limits.abilities)),
            commands: Commands::default(),
            cues: Vec::new(),
            cues_suppressed: false,
            actor: ActorInfo::default(),
            suppress_grants: false,
            confirm_input: None,
            cancel_input: None,
            resetting: false,
            loading: false,
            leaving: false,
        }
    }

    pub fn position(&self, handle: EffectHandle) -> Option<usize> {
        let found = self
            .places
            .binary_search_by_key(&handle.number(), |place| place.0)
            .ok()?;
        let at = usize::from(self.places.get(found)?.1);
        // The number alone does not tell the effects of two entities apart.
        (self.effects.get(at)?.handle() == Some(handle)).then_some(at)
    }

    /// The same, trying `at` first, so that a pass in list order does not search.
    pub fn position_from(&self, handle: EffectHandle, at: usize) -> Option<usize> {
        match self.effects.get(at) {
            Some(active) if active.handle() == Some(handle) => Some(at),
            _ => self.position(handle),
        }
    }

    pub fn effect(&self, handle: EffectHandle) -> Option<&ActiveEffect> {
        self.effects.get(self.position(handle)?)
    }

    pub fn effect_mut(&mut self, handle: EffectHandle) -> Option<&mut ActiveEffect> {
        let index = self.position(handle)?;
        self.effects.get_mut(index)
    }

    /// Modifiers of every active effect, attached or not, so that
    /// reattaching one never runs out of room.
    pub fn modifiers_held(&self) -> usize {
        self.held_modifiers
    }
}
