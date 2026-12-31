//! Any number of values of the caller given as one map, and the runs of an
//! ability ended from outside it, both as a module or a graph calls them.

use super::{GasProbe, check, health};
use crate::setup::{AMOUNT, LASTING};
use gas_godot::{AbilitySystemComponent, with_world};
use godot::classes::ClassDb;
use godot::prelude::*;

fn map(pairs: &[(&str, f64)]) -> Variant {
    let mut made = Dictionary::<StringName, f64>::new();
    for (tag, value) in pairs {
        made.set(&StringName::from(*tag), *value);
    }
    made.to_variant()
}

fn said(answer: Variant) -> bool {
    matches!(answer.try_to::<bool>(), Ok(true))
}

fn given(component: &mut Gd<AbilitySystemComponent>, pairs: &[(&str, f64)]) -> bool {
    let name = StringName::from("Hex").to_variant();
    let args = [name, 1.0.to_variant(), map(pairs)];
    said(component.call("apply_effect_with_values", &args))
}

/// `apply_effect_with_values` of a map with no types of its own, as a graph or a
/// module may make one: names of either kind and whole numbers are read, and a
/// key or a value that is neither applies nothing, without ending the call.
fn loose(component: &mut Gd<AbilitySystemComponent>) -> bool {
    let call = |component: &mut Gd<AbilitySystemComponent>, map: &VarDictionary| {
        let name = StringName::from("Hex").to_variant();
        let args = [name, 1.0.to_variant(), map.to_variant()];
        let answer = component.try_call("apply_effect_with_values", &args);
        matches!(answer.map(|held| held.try_to::<bool>()), Ok(Ok(value)) if value)
    };
    let mut made = VarDictionary::new();
    made.set(LASTING, 4.0);
    made.set(&StringName::from(AMOUNT), -7);
    let applied = call(component, &made) && brought(component) == Some((Some(4.0), Some(-7.0)));
    component.bind().remove_effect("Hex".into());
    let mut key = VarDictionary::new();
    key.set(5, 1.0);
    let mut value = VarDictionary::new();
    value.set(LASTING, "long");
    let refused = [key, value].iter().all(|wrong| {
        let name = StringName::from("Hex").to_variant();
        let args = [name, 1.0.to_variant(), wrong.to_variant()];
        let answer = component.try_call("apply_effect_with_values", &args);
        matches!(answer.map(|held| held.try_to::<bool>()), Ok(Ok(false)))
    });
    applied && refused && !component.bind().has_effect("Hex".into())
}

/// Whether the engine is still told the map is one of tag names to numbers, which
/// is what the pins of a graph are made from.
fn declared_typed() -> bool {
    let named = |held: &VarDictionary, key: &str| held.get(key).map(|value| value.to_string());
    let methods = ClassDb::singleton().class_get_method_list("AbilitySystemComponent");
    let mut methods = methods.iter_shared();
    let held =
        methods.find(|held| named(held, "name").as_deref() == Some("apply_effect_with_values"));
    let arguments = held.and_then(|held| held.get("args"));
    let arguments = arguments.and_then(|held| held.try_to::<Array<VarDictionary>>().ok());
    let map = arguments.and_then(|held| held.get(2));
    let hint = map.and_then(|held| named(&held, "hint_string"));
    hint.as_deref() == Some("StringName;float")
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
    pub(crate) fn mapped(&self) -> bool {
        let held = self.values_in_a_map();
        held & self.runs_ended() & self.an_attribute_not_held()
    }

    /// An entity with no set that declares an attribute: reading it answers 0 and
    /// writing it answers no, and each says why.
    fn an_attribute_not_held(&self) -> bool {
        let bare = AbilitySystemComponent::new_alloc();
        self.to_gd().upcast::<Node>().add_child(&bare);
        let name = StringName::from("Health");
        let read = bare.bind().get_attribute(name.clone()) == 0.0;
        let written = !bare.bind().set_base_attribute(name, 5.0);
        let here = bare.bind().entity().is_some();
        bare.free();
        check("an_attribute_not_held_is_said", here && read && written)
    }

    fn values_in_a_map(&self) -> bool {
        let mut hero = self.component("Sent/AbilitySystemComponent");
        let pairs = [(LASTING, 4.0), (AMOUNT, -7.0)];
        let applied = given(&mut hero, &pairs)
            && brought(&hero) == Some((Some(4.0), Some(-7.0)))
            && health(&hero) == Some(93.0);
        hero.bind().remove_effect("Hex".into());
        let mut held = check("a_map_of_values_is_applied", applied);
        held &= check(
            "a_map_nobody_typed_is_read_entry_by_entry",
            loose(&mut hero),
        );
        held &= check("the_map_is_declared_typed", declared_typed());
        let before = health(&hero);
        let refused = !given(&mut hero, &[(LASTING, 1.0), ("Data.Nobody", 1.0)])
            && !given(&mut hero, &[(LASTING, f64::NAN)])
            && !hero.bind().has_effect("Hex".into())
            && health(&hero) == before;
        held &= check("a_wrong_entry_of_the_map_applies_nothing", refused);
        let copy = self.component("Taken/AbilitySystemComponent");
        copy.bind().remove_effect("Hex".into());
        let name = StringName::from("Hex").to_variant();
        let args = [copy.to_variant(), name, 1.0.to_variant(), map(&pairs)];
        let sent = said(hero.call("apply_effect_to_with_values", &args))
            && brought(&copy) == Some((Some(4.0), Some(-7.0)));
        copy.bind().remove_effect("Hex".into());
        held & check("a_map_of_values_is_sent_to_another_entity", sent)
    }

    fn runs_ended(&self) -> bool {
        let mut hero = self.component("Hero/AbilitySystemComponent");
        let name = StringName::from("Dash").to_variant();
        let grant = hero.call("grant_ability_ref", std::slice::from_ref(&name));
        let mut started = || said(hero.call("try_activate_grant", std::slice::from_ref(&grant)));
        let first = started();
        let ended = |method: &str, by: &Variant| {
            let mut hero = self.component("Hero/AbilitySystemComponent");
            said(hero.call(method, std::slice::from_ref(by)))
        };
        let one = first && ended("cancel_grant", &grant) && !ended("cancel_grant", &grant);
        let mut held = check("a_run_of_one_grant_is_cancelled", one);
        let second = started();
        let named = second && ended("cancel_ability", &name) && !ended("cancel_ability", &name);
        held &= check("a_run_is_cancelled_by_the_name_of_its_ability", named);
        let tag = StringName::from(LASTING).to_variant();
        let none = !ended("cancel_abilities_with_tag", &tag);
        held &= check("a_tag_no_run_carries_cancels_nothing", none);
        let other = hero.call("grant_ability_ref", std::slice::from_ref(&name));
        let start = |held: &Variant| {
            let mut hero = self.component("Hero/AbilitySystemComponent");
            said(hero.call("try_activate_grant", std::slice::from_ref(held)))
        };
        let running = |held: &Variant| ended("cancel_grant", held);
        let later = start(&other) && ended("cancel_ability", &name) && !running(&other);
        held &= check("a_name_cancels_the_run_of_a_later_grant", later);
        let both = start(&grant) && start(&other) && ended("cancel_ability", &name);
        let none_left = !running(&grant) && !running(&other);
        held &= check("a_name_cancels_every_run_of_its_ability", both && none_left);
        held &= said(hero.call("remove_grant", &[other]));
        said(hero.call("remove_grant", &[grant])) && held
    }
}
