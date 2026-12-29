//! Effects applied with numbers of the caller, as a graph asks the component
//! for them: what they last, what they do, what is refused and what a warmed
//! application asks of the allocator.

use super::{GasProbe, check, counted, health};
use crate::setup::{AMOUNT, LASTING};
use gas_godot::{AbilitySystemComponent, library, with_world};
use godot::prelude::*;

/// What an active effect of the component holds.
#[derive(Debug, PartialEq)]
struct Held {
    remaining: f64,
    duration: f64,
    stacks: u32,
    amount: Option<f64>,
    lasting: Option<f64>,
}

fn held(component: &Gd<AbilitySystemComponent>, name: &str) -> Vec<Held> {
    let entity = component.bind().entity();
    let definition = library().and_then(|library| library.find_effect(name).cloned());
    let (Some(entity), Some(definition)) = (entity, definition) else {
        return Vec::new();
    };
    let read = with_world(|world| {
        let (amount, lasting) = (world.table().find(AMOUNT), world.table().find(LASTING));
        let made = world
            .effects(entity)
            .iter()
            .filter(|active| std::rc::Rc::ptr_eq(&active.spec().definition, &definition));
        made.map(|active| Held {
            remaining: active.time_remaining(),
            duration: active.spec().duration,
            stacks: active.stack_count(),
            amount: amount.and_then(|tag| active.spec().caller(tag)),
            lasting: lasting.and_then(|tag| active.spec().caller(tag)),
        })
        .collect::<Vec<Held>>()
    });
    read.into_iter().flatten().collect()
}

fn elapse(component: &Gd<AbilitySystemComponent>, seconds: f64) {
    if let Some(entity) = component.bind().entity() {
        let _ = with_world(|world| world.advance(entity, seconds, None));
    }
}

fn said(answer: Variant) -> bool {
    matches!(answer.try_to::<bool>(), Ok(true))
}

/// Calls `apply_effect_with` through the engine, giving only the first `given` pairs.
fn ask(
    component: &mut Gd<AbilitySystemComponent>,
    name: &str,
    pairs: &[(&str, f64)],
    given: usize,
) -> bool {
    let mut args = Vec::from([StringName::from(name).to_variant(), 1.0.to_variant()]);
    for (tag, value) in pairs.iter().take(given) {
        args.push(StringName::from(*tag).to_variant());
        args.push(value.to_variant());
    }
    said(component.call("apply_effect_with", &args))
}

fn only(remaining: f64, amount: Option<f64>, lasting: Option<f64>) -> Vec<Held> {
    Vec::from([Held {
        remaining,
        duration: remaining,
        stacks: 1,
        amount,
        lasting,
    }])
}

impl GasProbe {
    pub(crate) fn called(&self) -> bool {
        let mut held = self.brought();
        held &= self.refused();
        held &= self.again();
        held & self.warmed()
    }

    /// No, one and two pairs, on the component and on another one, then saved
    /// and put back.
    fn brought(&self) -> bool {
        let mut hero = self.component("Sent/AbilitySystemComponent");
        let copy = self.component("Taken/AbilitySystemComponent");
        let none = ask(&mut hero, "Hex", &[], 0)
            && held(&hero, "Hex") == only(5.0, None, None)
            && health(&hero) == Some(99.0);
        hero.bind().remove_effect("Hex".into());
        let one = ask(&mut hero, "Hex", &[(LASTING, 3.0)], 1)
            && held(&hero, "Hex") == only(3.0, None, Some(3.0));
        hero.bind().remove_effect("Hex".into());
        let pairs = [(LASTING, 4.0), (AMOUNT, -7.0)];
        let two = ask(&mut hero, "Hex", &pairs, 2)
            && held(&hero, "Hex") == only(4.0, Some(-7.0), Some(4.0))
            && health(&hero) == Some(93.0);
        let mut ok = check("values_are_applied_none_one_and_two", none && one && two);

        let record = hero.bind().save_state();
        let back = copy.bind().load_state(record)
            && held(&copy, "Hex") == held(&hero, "Hex")
            && health(&copy) == Some(93.0);
        ok &= check("a_loaded_effect_keeps_its_values_and_duration", back);
        elapse(&copy, 4.0);
        let ended = held(&copy, "Hex").is_empty() && health(&copy) == Some(100.0);
        ok &= check("a_loaded_effect_ends_after_its_duration", ended);

        let sent = said(hero.call(
            "apply_effect_to_with",
            &[
                copy.to_variant(),
                StringName::from("Hex").to_variant(),
                1.0.to_variant(),
                StringName::from(AMOUNT).to_variant(),
                (-2.0).to_variant(),
                StringName::from(LASTING).to_variant(),
                6.0.to_variant(),
            ],
        ));
        let there = held(&copy, "Hex") == only(6.0, Some(-2.0), Some(6.0));
        ok &= check("values_are_sent_to_another_entity", sent && there);
        hero.bind().remove_effect("Hex".into());

        // A duration of nothing or less is held until time next passes.
        let zero =
            ask(&mut hero, "Hex", &[(LASTING, 0.0)], 1) && hero.bind().has_effect("Hex".into());
        elapse(&hero, 0.001);
        let gone = !hero.bind().has_effect("Hex".into());
        let less = ask(&mut hero, "Hex", &[(LASTING, -1.0)], 1);
        elapse(&hero, 0.001);
        let over = !hero.bind().has_effect("Hex".into()) && health(&hero) == Some(100.0);
        ok & check(
            "a_duration_of_nothing_ends_as_time_passes",
            zero && gone && less && over,
        )
    }

    /// Each wrong pair applies nothing.
    fn refused(&self) -> bool {
        let mut hero = self.component("Sent/AbilitySystemComponent");
        let wrong: [&[(&str, f64)]; 6] = [
            &[("Data.Nobody", 1.0)],
            &[(LASTING, 1.0), ("Data.Nobody", 1.0)],
            &[(LASTING, 1.0), (LASTING, 2.0)],
            &[(LASTING, f64::NAN)],
            &[(LASTING, 1.0), (AMOUNT, f64::INFINITY)],
            &[("", 1.0)],
        ];
        let none = wrong
            .iter()
            .all(|pairs| !ask(&mut hero, "Hex", pairs, pairs.len()));
        let untouched = !hero.bind().has_effect("Hex".into()) && health(&hero) == Some(100.0);
        check("a_wrong_pair_applies_nothing", none && untouched)
    }

    /// A stack takes the duration of the application that refreshes it.
    fn again(&self) -> bool {
        let mut hero = self.component("Sent/AbilitySystemComponent");
        let first = ask(&mut hero, "Mark", &[(LASTING, 3.0)], 1);
        elapse(&hero, 1.0);
        let second = ask(&mut hero, "Mark", &[(LASTING, 9.0)], 1);
        let stacked = held(&hero, "Mark")
            == [Held {
                remaining: 9.0,
                duration: 9.0,
                stacks: 2,
                amount: None,
                lasting: Some(9.0),
            }];
        // Nothing brought: the refreshed stack lasts what the effect says.
        let plain = ask(&mut hero, "Mark", &[], 0)
            && held(&hero, "Mark").first().map(|held| held.remaining) == Some(5.0);
        hero.bind().remove_effect("Mark".into());
        check(
            "a_stack_takes_the_duration_last_brought",
            first && second && stacked && plain,
        )
    }

    /// Two pairs cost a warmed application nothing more than none, from Rust
    /// and through the engine.
    fn warmed(&self) -> bool {
        let mut hero = self.component("Sent/AbilitySystemComponent");
        let [hex, mark, lasting, amount] = ["Hex", "Mark", LASTING, AMOUNT].map(StringName::from);
        let mut told = true;
        let mut measure = |name: &StringName, remove: bool| {
            let asc = hero.bind();
            let plain = counted::made(|| {
                told &= asc.apply_effect(name.clone(), 1.0);
                if remove {
                    asc.remove_effect(name.clone());
                }
            });
            // An application without values between two with them.
            let called = counted::made(|| {
                told &= asc.apply_effect(name.clone(), 1.0);
                told &= asc.apply_effect_with(
                    name.clone(),
                    1.0,
                    lasting.clone(),
                    3.0,
                    amount.clone(),
                    -1.0,
                );
                if remove {
                    asc.remove_effect(name.clone());
                }
            });
            (plain, called)
        };
        let fresh = measure(&hex, true);
        let stacked = measure(&mark, false);
        let args = [
            hex.to_variant(),
            1.0.to_variant(),
            lasting.to_variant(),
            3.0.to_variant(),
            amount.to_variant(),
            (-1.0).to_variant(),
        ];
        let removed = [hex.to_variant()];
        let mut through = |method: &str, args: &[Variant]| {
            counted::made(|| {
                told &= said(hero.call(method, args));
                hero.call("remove_effect", &removed);
            })
        };
        // What a call through the engine costs on its own, then with two pairs.
        let engine_plain = through("apply_effect", &args[..2]);
        let engine = through("apply_effect_with", &args);
        hero.bind().remove_effect(mark);
        let line = [fresh.0, fresh.1, stacked.0, stacked.1, engine_plain, engine]
            .map(|made| made.to_string())
            .join(" ");
        godot::global::print(&[GString::from(&line).to_variant()]);
        check(
            "applications_with_values_allocate_nothing",
            told && fresh.1 == 0 && stacked.1 == 0 && engine == engine_plain,
        )
    }
}
