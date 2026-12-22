//! Effects a game writes by hand beside the ones its document declares: they
//! stack, wait on a tag, follow each other and loop, so that the component's
//! signals about them have something to say.

use crate::generated::{HEALTH, MANA};
use crate::listen::Ears;
use gas_core::attributes::{AttributeRef, ModifierOp};
use gas_core::effects::{
    CaptureActor, CaptureDefinition, CapturePolicy, CaptureValue, Component, DurationPolicy,
    EffectDefinition, Modifier, OnReapplication, StackingType,
};
use gas_core::identity::AttributeId;
use gas_core::library::Library;
use gas_core::magnitudes::{AttributeBased, Calculation, Magnitude, Scalable, Shape};
use gas_core::tags::{Operator, TagDeclarations, TagId, TagQuery, TagQueryExpression, TagTable};
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, ActorInfo, CommitStatus, Cost, CostMode, Flow,
    NetExecutionPolicy, NetSecurityPolicy,
};
use gas_godot::{AbilitySystemComponent, with_world};
use godot::classes::Node;
use godot::prelude::*;
use std::rc::Rc;

/// The tag Gated waits on, and the one Flicker holds while it is not there.
pub const SHINY: &str = "Gear.Shiny";
const FLICKER: &str = "Mark.Flicker";
/// The tag a Rally leaves, which a replica sees arrive.
const RALLIED: &str = "State.Rallied";

/// Pays and applies one effect to whoever activated it.
struct Inspires(Rc<EffectDefinition>);

impl Ability for Inspires {
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow {
        if cx.commit().status == CommitStatus::Success {
            let (entity, level) = (cx.entity(), cx.level());
            // A refused effect leaves the cost paid, as any ability does.
            let _applied = cx.world.apply(entity, Some(entity), &self.0, level);
        }
        Flow::Returned
    }
}

/// An ability a replica asks the authority to run.
fn asked(effect: &Rc<EffectDefinition>, security: NetSecurityPolicy) -> AbilityDefinition {
    let applied = Rc::clone(effect);
    let factory =
        Rc::new(move || Some(Box::new(Inspires(Rc::clone(&applied))) as Box<dyn Ability>));
    let mut made = AbilityDefinition::new(factory);
    made.net_execution_policy = NetExecutionPolicy::ServerInitiated;
    made.net_security_policy = security;
    made.costs = vec![Cost {
        mode: CostMode::Absolute,
        target: MANA,
        reference: None,
        amount: Scalable::flat(5.0),
    }];
    made
}

pub fn tags(declarations: &mut TagDeclarations) -> Option<()> {
    declarations.add(FLICKER).ok()?;
    declarations.add(RALLIED).ok().map(|_| ())
}

fn without(tag: TagId) -> TagQuery {
    TagQuery::new(TagQueryExpression {
        operator: Operator::NoneOf,
        tags: vec![tag],
        expressions: Vec::new(),
    })
}

fn requiring(tag: TagId, held: Vec<TagId>) -> EffectDefinition {
    let mut made = EffectDefinition::new(DurationPolicy::Infinite);
    made.components.push(Component::Requirements {
        application: TagQuery::default(),
        ongoing: without(tag),
        removal: TagQuery::default(),
    });
    if !held.is_empty() {
        made.components.push(Component::TargetTags(held));
    }
    made
}

fn following(target: AttributeId, read: AttributeId) -> Modifier {
    let capture = CaptureDefinition {
        actor: CaptureActor::Target,
        attribute: AttributeRef {
            set: None,
            attribute: read,
        },
        value: CaptureValue::Current,
        policy: CapturePolicy::Live,
    };
    Modifier {
        attribute: AttributeRef {
            set: None,
            attribute: target,
        },
        operation: ModifierOp::Add,
        magnitude: Magnitude::AttributeBased(Box::new(AttributeBased {
            capture,
            calculation: Calculation::Magnitude,
            shape: Shape {
                coefficient: Some(Scalable::flat(2.0)),
                pre_add: None,
                post_add: None,
            },
            curve: None,
            source_requirements: TagQuery::default(),
            target_requirements: TagQuery::default(),
        })),
        channel: 0,
        source_requirements: TagQuery::default(),
        target_requirements: TagQuery::default(),
    }
}

/// Adds the hand-written effects to the library the document filled.
pub fn declare(library: &mut Library, table: &TagTable) -> Option<()> {
    let mut sticky = EffectDefinition::new(DurationPolicy::Duration);
    sticky.duration = 30.0;
    sticky.stacking.kind = StackingType::AggregateByTarget;
    sticky.stacking.limit = 2;
    sticky.stacking.duration_refresh = OnReapplication::Restart;
    library.effect("Sticky", sticky).ok()?;
    library
        .effect("Gated", requiring(table.find(SHINY)?, Vec::new()))
        .ok()?;
    let flicker = table.find(FLICKER)?;
    library
        .effect("Flicker", requiring(flicker, vec![flicker]))
        .ok()?;
    let mut chase = EffectDefinition::new(DurationPolicy::Infinite);
    chase.modifiers.push(following(HEALTH, MANA));
    library.effect("ChaseMana", chase).ok()?;
    let mut chase = EffectDefinition::new(DurationPolicy::Infinite);
    chase.modifiers.push(following(MANA, HEALTH));
    library.effect("ChaseHealth", chase).ok()?;
    let mut itself = EffectDefinition::new(DurationPolicy::Infinite);
    itself.modifiers.push(following(HEALTH, HEALTH));
    library.effect("Itself", itself).ok()?;
    let mut rallied = EffectDefinition::new(DurationPolicy::Infinite);
    rallied
        .components
        .push(Component::TargetTags(vec![table.find(RALLIED)?]));
    let rallied = Rc::new(rallied);
    let open = NetSecurityPolicy::ClientOrServer;
    library.ability("Rally", asked(&rallied, open)).ok()?;
    // The same, but only the authority may start it.
    let closed = NetSecurityPolicy::ServerOnly;
    library.ability("Decree", asked(&rallied, closed)).ok()?;
    Some(())
}

fn name(text: &str) -> Variant {
    StringName::from(text).to_variant()
}

/// Provokes what the hand-written effects are for and checks what was heard.
pub fn conditions(hero: Gd<Node>, ears: &Ears) -> Vec<(&'static str, bool)> {
    let Ok(component) = hero.clone().try_cast::<AbilitySystemComponent>() else {
        return vec![("conditions_found_the_component", false)];
    };
    let foe = hero.try_get_node_as::<Node>("../../Foe");
    let body = hero.get_parent();
    let mut object = hero.upcast::<Object>();
    let before = |signal: &str| ears.count(signal);
    let start = (
        before("active_effect_stack_changed"),
        before("active_effect_stack_overflowed"),
        before("active_effect_refreshed"),
        before("active_effect_inhibition_changed"),
        before("effect_requirement_cycle_aborted"),
        before("live_magnitude_cycle_aborted"),
        before("effect_application_refused"),
    );
    for _ in 0..3 {
        object.call("apply_effect", &[name("Sticky"), 1.0.to_variant()]);
    }
    let shortened = component.bind().entity().is_some_and(|entity| {
        with_world(|world| {
            let handle = world.observe(entity).and_then(|seen| {
                seen.effects.iter().find_map(|row| {
                    (row.definition.stacking.limit == 2)
                        .then_some(row.handle)
                        .flatten()
                })
            });
            handle.is_some_and(|handle| world.set_effect_duration(handle, 5.0).is_ok())
        })
        .is_ok_and(|done| done)
    });
    object.call("remove_effect", &[name("Sticky")]);
    object.call("apply_effect", &[name("Gated"), 1.0.to_variant()]);
    object.call("add_loose_tag", &[name(SHINY)]);
    object.call("remove_loose_tag", &[name(SHINY)]);
    object.call("remove_effect", &[name("Gated")]);
    object.call("apply_effect", &[name("Flicker"), 1.0.to_variant()]);
    object.call("remove_effect", &[name("Flicker")]);
    object.call("apply_effect", &[name("ChaseMana"), 1.0.to_variant()]);
    object.call("apply_effect", &[name("ChaseHealth"), 1.0.to_variant()]);
    object.call("set_base_attribute", &[name("Mana"), 60.0.to_variant()]);
    object.call("remove_effect", &[name("ChaseMana")]);
    object.call("remove_effect", &[name("ChaseHealth")]);
    object.call("set_base_attribute", &[name("Mana"), 50.0.to_variant()]);
    object.call("apply_effect", &[name("Itself"), 1.0.to_variant()]);
    let moved =
        component
            .bind()
            .entity()
            .zip(foe.zip(body))
            .is_some_and(|(entity, (foe, body))| {
                let info = ActorInfo::new(
                    Some(gas_godot::actor(&body)),
                    Some(gas_godot::actor(&foe)),
                    None,
                );
                with_world(|world| world.bind_actor(entity, info)).is_ok()
            });
    let decided = component.bind().entity().is_some_and(|entity| {
        with_world(|world| {
            world.confirm(entity);
            world.cancel_input(entity);
            gas_godot::ability_handle(world, entity, "Strike")
                .is_some_and(|handle| world.bind_ability_input(handle, 1, true))
        })
        .is_ok_and(|done| done)
    });
    vec![
        (
            "effect_stacks_changed",
            before("active_effect_stack_changed") > start.0,
        ),
        (
            "effect_stack_overflowed",
            before("active_effect_stack_overflowed") > start.1,
        ),
        (
            "effect_was_refreshed",
            before("active_effect_refreshed") > start.2,
        ),
        (
            "effect_time_was_changed",
            shortened && before("active_effect_time_changed") > 0,
        ),
        (
            "effect_was_inhibited",
            before("active_effect_inhibition_changed") >= start.3 + 2,
        ),
        (
            "effect_requirements_looped",
            before("effect_requirement_cycle_aborted") > start.4,
        ),
        (
            "effect_magnitudes_looped",
            before("live_magnitude_cycle_aborted") > start.5,
        ),
        (
            "effect_application_was_refused",
            before("effect_application_refused") > start.6,
        ),
        (
            "actor_info_was_told_to_change",
            moved && before("ability_actor_info_changed") > 0,
        ),
        (
            "input_was_confirmed_and_cancelled",
            decided && before("generic_confirmed") > 0 && before("generic_cancelled") > 0,
        ),
        (
            "ability_was_bound_to_an_input",
            before("ability_spec_changed") > 0,
        ),
    ]
}
