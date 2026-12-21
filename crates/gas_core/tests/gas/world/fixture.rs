//! A world with one actor holding the original tests' attributes, and the
//! effects they make.

use crate::attributes::fixture::{Clamped, driver_set};
use gas_core::attributes::{AttributeError, AttributeRef, ModifierOp};
use gas_core::effects::{
    ApplicationResult, DurationPolicy, EffectDefinition, Modifier, Stacking, StackingType,
};
use gas_core::identity::{AttributeId, EffectHandle, EntityId};
use gas_core::magnitudes::{Magnitude, Scalable};
use gas_core::tags::{TagDeclarations, TagError, TagId, TagQuery, TagQueryExpression, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{
    ConfigError, EntitySetup, Limits, Listener, Notice, SpawnError, World, WorldConfig,
};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Debug)]
pub enum Fail {
    Tags,
    Config,
    Spawn,
    Attribute,
    Missing,
}

impl From<TagError> for Fail {
    fn from(_: TagError) -> Self {
        Self::Tags
    }
}

impl From<ConfigError> for Fail {
    fn from(_: ConfigError) -> Self {
        Self::Config
    }
}

impl From<SpawnError> for Fail {
    fn from(_: SpawnError) -> Self {
        Self::Spawn
    }
}

impl From<AttributeError> for Fail {
    fn from(_: AttributeError) -> Self {
        Self::Attribute
    }
}

pub type Outcome = Result<(), Fail>;

/// Always rolls the same number.
pub struct Dice(pub f32);

impl RandomSource for Dice {
    fn randf(&mut self) -> f32 {
        self.0
    }
}

#[derive(Clone, Copy)]
pub struct Tags {
    pub stunned: TagId,
    pub burning: TagId,
    pub marked: TagId,
}

#[derive(Default)]
pub struct Heard(pub RefCell<Vec<Notice>>);

impl Listener for Heard {
    fn notify(&self, _: &mut World, _: EntityId, notice: &Notice) {
        self.0.borrow_mut().push(notice.clone());
    }
}

impl Heard {
    pub fn count(&self, wanted: impl Fn(&Notice) -> bool) -> usize {
        self.0
            .borrow()
            .iter()
            .filter(|notice| wanted(notice))
            .count()
    }
}

pub struct Rig {
    pub world: World,
    pub actor: EntityId,
    pub tags: Tags,
    pub heard: Rc<Heard>,
}

pub fn rig_with(limits: Limits) -> Result<Rig, Fail> {
    let mut table = TagTable::build(&TagDeclarations::default())?;
    let tags = Tags {
        stunned: table.intern("State.Stunned")?,
        burning: table.intern("State.Burning")?,
        marked: table.intern("State.Marked")?,
    };
    let mut world = World::new(WorldConfig {
        limits,
        table,
        random: Box::new(Dice(0.5)),
    })?;
    let actor = spawn(&mut world)?;
    let heard = Rc::new(Heard::default());
    world.listen(actor, heard.clone()).ok_or(Fail::Missing)?;
    Ok(Rig {
        world,
        actor,
        tags,
        heard,
    })
}

pub fn rig() -> Result<Rig, Fail> {
    rig_with(Limits::default())
}

pub fn spawn(world: &mut World) -> Result<EntityId, Fail> {
    Ok(world.spawn(&EntitySetup {
        sets: vec![driver_set(Rc::new(Clamped)).into()],
        ..EntitySetup::default()
    })?)
}

pub fn modifier(attribute: AttributeId, operation: ModifierOp, value: f64) -> Modifier {
    Modifier {
        attribute: AttributeRef {
            set: None,
            attribute,
        },
        operation,
        magnitude: Magnitude::Scalable(Scalable::flat(value)),
        channel: 0,
        source_requirements: TagQuery::default(),
        target_requirements: TagQuery::default(),
    }
}

pub fn add(attribute: AttributeId, value: f64) -> Modifier {
    modifier(attribute, ModifierOp::Add, value)
}

pub fn effect(policy: DurationPolicy, modifiers: Vec<Modifier>) -> EffectDefinition {
    let mut made = EffectDefinition::new(policy);
    made.modifiers = modifiers;
    made
}

pub fn instant(modifiers: Vec<Modifier>) -> EffectDefinition {
    effect(DurationPolicy::Instant, modifiers)
}

pub fn lasting(modifiers: Vec<Modifier>, seconds: f64) -> EffectDefinition {
    let mut made = effect(DurationPolicy::Duration, modifiers);
    made.duration = seconds;
    made
}

pub fn infinite(modifiers: Vec<Modifier>) -> EffectDefinition {
    effect(DurationPolicy::Infinite, modifiers)
}

pub fn periodic(modifiers: Vec<Modifier>, period: f64) -> EffectDefinition {
    let mut made = infinite(modifiers);
    made.period = period;
    made
}

pub fn turns(modifiers: Vec<Modifier>, count: u32) -> EffectDefinition {
    let mut made = effect(DurationPolicy::TurnBased, modifiers);
    made.turns = count;
    made
}

pub fn stacked(mut made: EffectDefinition, limit: u32) -> EffectDefinition {
    made.stacking = Stacking {
        kind: StackingType::AggregateByTarget,
        limit,
        factor_in_stack_count: true,
        ..Stacking::default()
    };
    made
}

pub fn any_of(tag: TagId) -> TagQuery {
    TagQuery::new(TagQueryExpression {
        operator: gas_core::tags::Operator::AnyOf,
        tags: vec![tag],
        expressions: Vec::new(),
    })
}

pub fn none_of(tag: TagId) -> TagQuery {
    TagQuery::new(TagQueryExpression {
        operator: gas_core::tags::Operator::NoneOf,
        tags: vec![tag],
        expressions: Vec::new(),
    })
}

impl Rig {
    pub fn apply(&mut self, definition: EffectDefinition) -> ApplicationResult {
        self.share(&Rc::new(definition))
    }

    pub fn share(&mut self, definition: &Rc<EffectDefinition>) -> ApplicationResult {
        self.world.apply(self.actor, None, definition, 1.0)
    }

    /// Apply an effect that stays and return its handle.
    pub fn hold(&mut self, definition: EffectDefinition) -> Result<EffectHandle, Fail> {
        self.apply(definition).handle.ok_or(Fail::Missing)
    }

    pub fn current(&self, attribute: AttributeId) -> Result<f64, Fail> {
        self.world
            .attributes(self.actor)
            .and_then(|held| held.current(attribute))
            .ok_or(Fail::Missing)
    }

    pub fn base(&self, attribute: AttributeId) -> Result<f64, Fail> {
        self.world
            .attributes(self.actor)
            .and_then(|held| held.base(attribute))
            .ok_or(Fail::Missing)
    }

    pub fn set_base(&mut self, attribute: AttributeId, value: f64) -> Outcome {
        Ok(self.world.set_base(self.actor, attribute, value)?)
    }

    pub fn tick(&mut self, delta: f64) -> bool {
        self.world.advance(self.actor, delta, None)
    }

    pub fn count(&self) -> usize {
        self.world.effects(self.actor).len()
    }

    pub fn has_tag(&self, tag: TagId) -> bool {
        self.world
            .tags(self.actor)
            .is_some_and(|held| held.has(tag, gas_core::tags::Match::Exact))
    }
}

pub fn close(left: f64, right: f64) -> bool {
    (left - right).abs() < 1e-4
}
