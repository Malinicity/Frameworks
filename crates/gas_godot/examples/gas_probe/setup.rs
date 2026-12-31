//! The world and the definitions of the probe, declared in code.

use gas_core::attributes::{
    AttributeDeclaration, AttributeRef, AttributeRules, ModifierOp, SetDefinition, SetId,
};
use gas_core::effects::{
    CaptureActor, CaptureDefinition, CapturePolicy, CaptureValue, Component, CueBinding, CueKind,
    DurationPolicy, EffectDefinition, Modifier, OnReapplication, StackingType,
};
use gas_core::identity::AttributeId;
use gas_core::library::Library;
use gas_core::magnitudes::{AttributeBased, Calculation, Magnitude, Scalable, SetByCaller, Shape};
use gas_core::tags::{TagDeclarations, TagQuery, TagTable};
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, Cost, CostMode, Flow, Limits, World, WorldConfig,
};
use gas_godot::{engine_stream, scene_ability};
use std::rc::Rc;

pub const HEALTH: AttributeId = AttributeId::new(1);
pub const STUNNED: &str = "State.Stunned";
const COOLING: &str = "Cooldown.Charge";
/// The tags under which a caller of `Hex` and `Mark` brings numbers.
pub const LASTING: &str = "Data.Duration";
pub const AMOUNT: &str = "Data.Amount";

#[derive(Debug)]
struct Free;

impl AttributeRules for Free {}

/// Ends as soon as it starts.
struct Once;

impl Ability for Once {
    fn activate(&self, _: &mut AbilityCx<'_>) -> Flow {
        Flow::Returned
    }
}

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

/// Takes a tenth of the health its source had when the spec was made.
fn blow() -> EffectDefinition {
    let mut effect = strike();
    for modifier in &mut effect.modifiers {
        modifier.magnitude = Magnitude::AttributeBased(Box::new(AttributeBased {
            capture: CaptureDefinition {
                actor: CaptureActor::Source,
                attribute: AttributeRef {
                    set: None,
                    attribute: HEALTH,
                },
                value: CaptureValue::Current,
                policy: CapturePolicy::Snapshot,
            },
            calculation: Calculation::Magnitude,
            shape: Shape {
                coefficient: Some(Scalable::flat(-0.1)),
                pre_add: None,
                post_add: None,
            },
            curve: None,
            source_requirements: TagQuery::default(),
            target_requirements: TagQuery::default(),
        }));
    }
    effect
}

/// Lasts 5 seconds and takes 1 of health, unless its caller brings other numbers.
fn hex(table: &TagTable) -> Option<EffectDefinition> {
    let brought = |name: &str, default: f64| {
        let tag = table.find(name)?;
        Some(Magnitude::SetByCaller(SetByCaller {
            tag,
            default,
            required: false,
        }))
    };
    let mut effect = EffectDefinition::new(DurationPolicy::Duration);
    effect.duration = 5.0;
    effect.duration_magnitude = brought(LASTING, 5.0);
    let mut modifiers = strike().modifiers;
    for modifier in &mut modifiers {
        modifier.magnitude = brought(AMOUNT, -1.0)?;
    }
    effect.modifiers = modifiers;
    Some(effect)
}

fn library(table: &TagTable) -> Option<Library> {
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
    library.effect("Blow", blow()).ok()?;
    library.effect("Hex", hex(table)?).ok()?;
    let mut mark = hex(table)?;
    mark.modifiers.clear();
    mark.stacking.kind = StackingType::AggregateByTarget;
    mark.stacking.duration_refresh = OnReapplication::Restart;
    library.effect("Mark", mark).ok()?;
    let endless = EffectDefinition::new(DurationPolicy::Infinite);
    library.effect("Endless", endless).ok()?;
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
    let mut cooling = EffectDefinition::new(DurationPolicy::Duration);
    cooling.duration = 8.0;
    cooling.components = vec![Component::TargetTags(vec![table.find(COOLING)?])];
    library.effect("Cooling", cooling).ok()?;
    let mut charge = AbilityDefinition::new(scene_ability("res://dash.tscn"));
    charge.cooldown_effect = library.find_effect("Cooling").cloned();
    library.ability("Charge", charge).ok()?;
    let once = AbilityDefinition::new(Rc::new(|| Some(Box::new(Once) as Box<dyn Ability>)));
    library.ability("Once", once).ok()?;
    let cue = |name: &str, kind: CueKind| {
        let tag = table.find(name)?;
        Some(CueBinding {
            tag,
            kind,
            magnitude_attribute: None,
            min_level: 0.0,
            max_level: 1.0,
            local_only: false,
        })
    };
    let mut spark = EffectDefinition::new(DurationPolicy::Instant);
    spark.cues = vec![cue(crate::cued::HANDLED, CueKind::OnApplication)?];
    library.effect("Spark", spark).ok()?;
    let mut aura = EffectDefinition::new(DurationPolicy::Infinite);
    aura.cues = vec![cue(crate::cued::HANDLED, CueKind::Persistent)?];
    library.effect("Aura", aura).ok()?;
    let mut burn = strike();
    burn.policy = DurationPolicy::Duration;
    burn.duration = 1.5;
    burn.period = 1.0;
    library.effect("Burn", burn).ok()?;
    Some(library)
}

fn world() -> Option<World> {
    let mut tags = TagDeclarations::default();
    tags.add(STUNNED).ok()?;
    tags.add(crate::at_work::CUE).ok()?;
    tags.add(COOLING).ok()?;
    tags.add(LASTING).ok()?;
    tags.add(AMOUNT).ok()?;
    for name in [
        crate::cued::UNHEARD,
        crate::cued::HANDLED,
        crate::cued::STAGED,
    ] {
        tags.add(name).ok()?;
    }
    World::new(WorldConfig {
        limits: Limits::default(),
        table: TagTable::build(&tags).ok()?,
        random: Box::new(engine_stream()),
    })
    .ok()
}

/// A probe with no world fails its first check.
pub fn install() {
    use godot::prelude::ToGodot;
    let built = world().and_then(|world| library(world.table()).map(|library| (world, library)));
    if let Some((world, library)) = built
        && gas_godot::install(world, library).is_err()
    {
        godot::global::push_error(&[godot::prelude::GString::from(
            "The probe was already installed.",
        )
        .to_variant()]);
    }
}
