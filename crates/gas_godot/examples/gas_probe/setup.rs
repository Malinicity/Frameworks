//! The world and the definitions of the probe, declared in code.

use gas_core::attributes::{
    AttributeDeclaration, AttributeRef, AttributeRules, ModifierOp, SetDefinition, SetId,
};
use gas_core::effects::{DurationPolicy, EffectDefinition, Modifier};
use gas_core::identity::AttributeId;
use gas_core::library::Library;
use gas_core::magnitudes::{Magnitude, Scalable};
use gas_core::tags::{TagDeclarations, TagQuery, TagTable};
use gas_core::world::{AbilityDefinition, Cost, CostMode, Limits, World, WorldConfig};
use gas_godot::{GodotRandom, scene_ability};
use std::rc::Rc;

pub const HEALTH: AttributeId = AttributeId::new(1);
pub const STUNNED: &str = "State.Stunned";

#[derive(Debug)]
struct Free;

impl AttributeRules for Free {}

fn strike() -> EffectDefinition {
    let mut effect = EffectDefinition::new(DurationPolicy::Instant);
    effect.modifiers.push(Modifier {
        attribute: AttributeRef {
            set: None,
            attribute: HEALTH,
        },
        operation: ModifierOp::Add,
        magnitude: Magnitude::Scalable(Scalable::flat(-10.0)),
        channel: 0,
        source_requirements: TagQuery::default(),
        target_requirements: TagQuery::default(),
    });
    effect
}

fn library() -> Option<Library> {
    let mut library = Library::default();
    library.attribute("Health", HEALTH).ok()?;
    let vital = SetDefinition {
        name: SetId::new(1),
        attributes: vec![AttributeDeclaration {
            id: HEALTH,
            base: 100.0,
            meta: false,
        }],
        rules: Rc::new(Free),
    };
    library.set("vital", vital.into()).ok()?;
    library.effect("Strike", strike()).ok()?;
    let mut brief = EffectDefinition::new(DurationPolicy::Duration);
    brief.duration = 0.001;
    library.effect("Brief", brief).ok()?;
    let mut stance = EffectDefinition::new(DurationPolicy::TurnBased);
    stance.turns = 2;
    library.effect("Stance", stance).ok()?;
    let dash = AbilityDefinition::new(scene_ability("res://dash.tscn"));
    library.ability("Dash", dash).ok()?;
    let mut leap = AbilityDefinition::new(scene_ability("res://dash.tscn"));
    leap.costs.push(Cost {
        mode: CostMode::Absolute,
        target: HEALTH,
        reference: None,
        amount: Scalable::flat(1000.0),
    });
    library.ability("Leap", leap).ok()?;
    Some(library)
}

fn world() -> Option<World> {
    let mut tags = TagDeclarations::default();
    tags.add(STUNNED).ok()?;
    tags.add(crate::at_work::CUE).ok()?;
    World::new(WorldConfig {
        limits: Limits::default(),
        table: TagTable::build(&tags).ok()?,
        random: Box::new(GodotRandom),
    })
    .ok()
}

/// A probe with no world fails its first check.
pub fn install() {
    use godot::prelude::ToGodot;
    if let (Some(world), Some(library)) = (world(), library())
        && gas_godot::install(world, library).is_err()
    {
        godot::global::push_error(&[godot::prelude::GString::from(
            "The probe was already installed.",
        )
        .to_variant()]);
    }
}
