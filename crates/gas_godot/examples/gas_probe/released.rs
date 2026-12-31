//! A spec made on release and applied on arrival, and the level a grant is
//! held at, both as a graph calls for them.

use super::{GasProbe, check, counted, health};
use crate::setup::{AMOUNT, LASTING};
use gas_core::world::GrantOptions;
use gas_godot::{AbilitySystemComponent, GasGrant, GasSpec, library, with_world};
use godot::prelude::*;

/// What a call by name answered; nothing when there is no such call.
fn asked<T>(on: &mut Gd<T>, method: &str, args: &[Variant]) -> Variant
where
    T: GodotClass + Inherits<Object>,
{
    let mut on = on.clone().upcast::<Object>();
    match on.try_call(method, args) {
        Ok(answer) => answer,
        Err(_) => Variant::nil(),
    }
}

fn yes(answer: Variant) -> bool {
    matches!(answer.try_to::<bool>(), Ok(true))
}

fn number(answer: Variant) -> Option<f64> {
    answer.try_to::<f64>().ok()
}

fn text(value: &str) -> Variant {
    StringName::from(value).to_variant()
}

fn made(source: &mut Gd<AbilitySystemComponent>, effect: &str) -> Variant {
    asked(
        source,
        "make_effect_spec",
        &[text(effect), 1.0.to_variant()],
    )
}

/// `set_by_caller` of the spec a call answered.
fn brings(spec: &Variant, tag: &str, value: f64) -> bool {
    let Ok(mut spec) = spec.try_to::<Gd<RefCounted>>() else {
        return false;
    };
    let args = [text(tag), value.to_variant()];
    yes(asked(&mut spec, "set_by_caller", &args))
}

/// The duration and the amount the active effect `Hex` was brought.
fn brought(component: &Gd<AbilitySystemComponent>) -> Option<(Option<f64>, Option<f64>)> {
    let entity = component.bind().entity()?;
    let read = with_world(|world| {
        let (lasting, amount) = (world.table().find(LASTING), world.table().find(AMOUNT));
        let held = world.effects(entity).first()?;
        let of = |tag: Option<_>| tag.and_then(|tag| held.spec().caller(tag));
        Some((of(lasting), of(amount)))
    });
    read.ok().flatten()
}

impl GasProbe {
    pub(crate) fn released(&self) -> bool {
        let held = self.a_spec_sent_later() & self.the_level_of_a_grant();
        held & self.a_spec_with_values()
    }

    /// `Blow` takes a tenth of what its source had of health when it was made.
    fn a_spec_sent_later(&self) -> bool {
        let mut shooter = self.component("Shooter/AbilitySystemComponent");
        let mut struck = self.component("Struck/AbilitySystemComponent");
        let spec = made(&mut shooter, "Blow");
        let untouched = health(&struck) == Some(100.0) && !spec.is_nil();
        let mut held = check("making_a_spec_applies_nothing", untouched);
        shooter.bind().set_base_attribute("Health".into(), 50.0);
        let arrived = yes(asked(
            &mut struck,
            "apply_effect_spec",
            std::slice::from_ref(&spec),
        ));
        held &= check(
            "a_spec_reads_its_source_when_it_is_made",
            arrived && health(&struck) == Some(90.0),
        );
        // Made at 50 of health, so it takes 5 whatever the source holds later.
        let spec = made(&mut shooter, "Blow");
        shooter.bind().set_base_attribute("Health".into(), 20.0);
        let args = [struck.to_variant(), spec];
        let sent = yes(asked(&mut shooter, "apply_effect_spec_to", &args));
        held &= check(
            "a_spec_is_sent_by_its_source",
            sent && health(&struck) == Some(85.0),
        );
        held &= check("a_warmed_application_of_a_spec_allocates_nothing", {
            let spec = made(&mut shooter, "Strike").try_to::<Gd<GasSpec>>();
            let before = health(&struck);
            let cost = spec.map(|spec| {
                let target = struck.bind();
                counted::made(|| {
                    target.apply_effect_spec(spec.clone());
                })
            });
            let taken = health(&struck) < before;
            struck.bind().set_base_attribute("Health".into(), 85.0);
            before == Some(85.0) && taken && matches!(cost, Ok(0))
        });
        held &= check("a_spec_of_no_effect_is_not_made", {
            made(&mut shooter, "Nobody").is_nil()
        });
        let spec = made(&mut shooter, "Blow");
        shooter.free();
        let late = yes(asked(&mut struck, "apply_effect_spec", &[spec]));
        held & check(
            "a_spec_outlives_its_source",
            late && health(&struck) == Some(83.0),
        )
    }

    fn a_spec_with_values(&self) -> bool {
        let mut struck = self.component("Struck/AbilitySystemComponent");
        let before = health(&struck);
        let spec = made(&mut struck, "Hex");
        let set = brings(&spec, AMOUNT, -7.0) && !brings(&spec, "Data.Nobody", 1.0);
        let applied = yes(asked(&mut struck, "apply_effect_spec", &[spec]));
        let lost = before.map(|held| held - 7.0);
        let mut held = check(
            "a_spec_brings_the_value_set_on_it",
            set && applied && health(&struck) == lost,
        );
        struck.bind().remove_effect("Hex".into());
        let mut map = Dictionary::<StringName, f64>::new();
        map.set(&StringName::from(AMOUNT), -3.0);
        map.set(&StringName::from(LASTING), 4.0);
        let args = [text("Hex"), 1.0.to_variant(), map.to_variant()];
        let spec = asked(&mut struck, "make_effect_spec_with_values", &args);
        let applied = yes(asked(&mut struck, "apply_effect_spec", &[spec]));
        held &= check(
            "a_spec_is_made_with_a_map_of_values",
            applied && brought(&struck) == Some((Some(4.0), Some(-3.0))),
        );
        struck.bind().remove_effect("Hex".into());
        held
    }

    fn the_level_of_a_grant(&self) -> bool {
        let mut struck = self.component("Struck/AbilitySystemComponent");
        let entity = struck.bind().entity();
        let definition = library().and_then(|library| library.find_ability("Once").cloned());
        let (Some(entity), Some(definition)) = (entity, definition) else {
            return check("the_level_of_a_grant_is_read", false);
        };
        let level = |struck: &mut Gd<AbilitySystemComponent>| {
            number(asked(struck, "get_ability_level", &[text("Once")]))
        };
        let none = level(&mut struck) == Some(0.0);
        let options = GrantOptions {
            level: 3.0,
            ..GrantOptions::default()
        };
        let granted = with_world(|world| world.grant(entity, &definition, options).is_ok());
        let grants = asked(&mut struck, "ability_grants", &[text("Once")]);
        let grants = grants.try_to::<Array<Gd<GasGrant>>>().ok();
        let Some(mut grant) = grants.and_then(|grants| grants.get(0)) else {
            return check("the_level_of_a_grant_is_read", false);
        };
        let read =
            level(&mut struck) == Some(3.0) && number(asked(&mut grant, "level", &[])) == Some(3.0);
        let mut held = check(
            "the_level_of_a_grant_is_read",
            none && granted == Ok(true) && read,
        );
        let left = struck.bind().remove_ability("Once".into());
        let gone =
            level(&mut struck) == Some(0.0) && number(asked(&mut grant, "level", &[])) == Some(0.0);
        held &= check("a_grant_taken_away_has_no_level", left && gone);
        held
    }
}
