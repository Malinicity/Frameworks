//! What a connected signal that carries a `GasNotice` asks of the Rust allocator: the one
//! block of the engine binding, and nothing of this library.

use crate::{GasProbe, check, counted};
use gas_core::identity::EntityId;
use gas_core::world::{Notice, World};
use gas_godot::{AbilitySystemComponent, GasNotice, TargetReticle3D, library, with_world};
use godot::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// The last notice a signal brought, kept while `keeping` is set.
#[derive(Default)]
struct Heard {
    keeping: bool,
    kept: Option<Gd<GasNotice>>,
    last: i64,
    times: u64,
}

fn listener(heard: &Rc<RefCell<Heard>>, at: usize) -> Callable {
    let heard = Rc::clone(heard);
    Callable::from_fn("noticed", move |arguments| {
        let notice = arguments
            .get(at)
            .and_then(|said| said.try_to::<Gd<GasNotice>>().ok());
        let Some(notice) = notice else {
            return;
        };
        let mut heard = heard.borrow_mut();
        heard.last = notice.instance_id().to_i64();
        heard.times += 1;
        if heard.keeping {
            heard.kept = Some(notice);
        }
    })
}

fn said(name: &str, made: u64, emissions: u64) -> bool {
    let line = ["cost ", name, " ", &made.to_string()].concat();
    godot::global::print(&[GString::from(&line).to_variant()]);
    let expected = emissions * counted::MEASURED as u64;
    check(&["noticed_", name].concat(), made == expected)
}

fn apply(world: &mut World, entity: EntityId, name: &str) -> bool {
    let Some(effect) = library().and_then(|library| library.find_effect(name).cloned()) else {
        return false;
    };
    world.apply(entity, None, &effect, 1.0).is_ok()
}

fn add_and_remove(world: &mut World, entity: EntityId, name: &str) -> bool {
    let Some(effect) = library().and_then(|library| library.find_effect(name).cloned()) else {
        return false;
    };
    world.apply(entity, None, &effect, 1.0).is_ok() && world.remove_effects_of(entity, &effect) == 1
}

/// Connect one listener of `signals` each, count `work`, and take them off again.
fn counted_with(
    component: &Gd<AbilitySystemComponent>,
    heard: &Rc<RefCell<Heard>>,
    signals: &[(&str, usize)],
    mut work: impl FnMut() -> bool,
) -> (u64, bool) {
    let mut component = component.clone();
    let connected: Vec<(StringName, Callable)> = signals
        .iter()
        .map(|(name, at)| (StringName::from(*name), listener(heard, *at)))
        .collect();
    for (name, heard) in &connected {
        component.connect(name, heard);
    }
    let mut done = true;
    let made = counted::made(|| done &= work());
    for (name, heard) in &connected {
        component.disconnect(name, heard);
    }
    (made, done)
}

impl GasProbe {
    pub(crate) fn noticed(&mut self) -> bool {
        let component = self.component("Noticed/AbilitySystemComponent");
        let Some(entity) = component.bind().entity() else {
            return check("the_noticed_entity_spawned", false);
        };
        let heard: Rc<RefCell<Heard>> = Rc::default();
        let mut held = true;
        let mut run = |name: &str, signals: &[(&str, usize)], work: &mut dyn FnMut() -> bool| {
            let before = heard.borrow().times;
            let (made, done) = counted_with(&component, &heard, signals, work);
            let told = heard.borrow().times > before;
            held &= said(name, made, signals.len() as u64);
            held &= check(&["noticed_", name, "_is_told"].concat(), done && told);
        };
        let applied = [("gameplay_effect_application_finished", 0)];
        run("applied", &applied, &mut || {
            with_world(|world| apply(world, entity, "Spark")).is_ok_and(|done| done)
        });
        let lasting = [("active_effect_added", 0), ("active_effect_removed", 0)];
        run("added_and_removed", &lasting, &mut || {
            with_world(|world| add_and_remove(world, entity, "Aura")).is_ok_and(|done| done)
        });
        let changed = [("attribute_changed", 3)];
        run("attribute", &changed, &mut || {
            with_world(|world| apply(world, entity, "Strike")).is_ok_and(|done| done)
        });
        let event = StringName::from(crate::setup::STUNNED);
        let events = [("gameplay_event_received", 0)];
        run("event", &events, &mut || {
            component.bind().send_gameplay_event(event.clone(), 1.0)
        });
        let leap = StringName::from("Leap");
        let granted = component.bind().grant_ability(leap.clone());
        let failed = [("ability_activation_failed_with_tag", 0)];
        run("refused", &failed, &mut || {
            !component.bind().try_activate_ability(leap.clone())
        });
        held &= check("the_refused_ability_was_granted", granted);
        held &= component.bind().remove_ability(leap);
        held &= self.aimed_grant(&component);
        held &= self.reticle_redraws();
        held &= self.effects_are_named(&component, entity);
        held & self.kept_notices(&component, &heard)
    }

    /// A changed attribute and an executed effect say which effect it was.
    fn effects_are_named(&self, component: &Gd<AbilitySystemComponent>, entity: EntityId) -> bool {
        let mut component = component.clone();
        let seen: Rc<RefCell<Vec<(&str, String)>>> = Rc::default();
        let listening = [("attribute_changed", 3), ("gameplay_effect_executed", 0)].map(
            |(signal, at): (&'static str, usize)| {
                let seen = Rc::clone(&seen);
                let heard = Callable::from_fn("named", move |arguments| {
                    let notice = arguments
                        .get(at)
                        .and_then(|said| said.try_to::<Gd<GasNotice>>().ok());
                    if let Some(notice) = notice {
                        let name = notice.bind().effect_name().to_string();
                        seen.borrow_mut().push((signal, name));
                    }
                });
                component.connect(signal, &heard);
                (signal, heard)
            },
        );
        let done = with_world(|world| {
            apply(world, entity, "Strike")
                && apply(world, entity, "Burn")
                && world.advance(entity, 1.0, None)
        });
        for (signal, heard) in &listening {
            component.disconnect(*signal, heard);
        }
        let expected = [
            ("attribute_changed", "Strike"),
            ("attribute_changed", "Burn"),
            ("gameplay_effect_executed", "Burn"),
        ];
        let named = expected.iter().all(|(signal, name)| {
            let seen = seen.borrow();
            seen.iter().any(|(at, said)| at == signal && said == name)
        });
        check(
            "a_notice_names_its_effect",
            done.is_ok_and(|done| done) && named,
        )
    }

    /// Activating a grant with an event, which the world keeps, asks for nothing.
    fn aimed_grant(&self, component: &Gd<AbilitySystemComponent>) -> bool {
        let name = StringName::from("Once");
        let Some(grant) = component.bind().grant_ability_ref(name.clone()) else {
            return check("the_aimed_ability_was_granted", false);
        };
        let event = StringName::from(crate::setup::STUNNED);
        let mut done = true;
        let made = counted::made(|| {
            let held = component.bind();
            done &= held.activate_grant_on(grant.clone(), event.clone(), component.clone());
        });
        let held = said("aimed_grant", made, 0);
        held & check(
            "the_aimed_grant_ran",
            done && component.bind().remove_ability(name),
        )
    }

    /// A mark that redraws asks for nothing with nobody connected, and for the one block of
    /// the engine binding with a receiver.
    fn reticle_redraws(&mut self) -> bool {
        let mut reticle = TargetReticle3D::new_alloc();
        self.base_mut().add_child(&reticle);
        let aimed = gas_core::signals::TargetData::default();
        let quiet = counted::made(|| reticle.bind_mut().follow(&aimed));
        let times = Rc::new(std::cell::Cell::new(0_u64));
        let heard = Rc::clone(&times);
        let listening = Callable::from_fn("redrawn", move |_| heard.set(heard.get() + 1));
        reticle.connect("redrawn", &listening);
        let made = counted::made(|| reticle.bind_mut().follow(&aimed));
        let told = times.get();
        reticle.free();
        let mut held = said("redrawn_to_nobody", quiet, 0);
        held &= said("redrawn", made, 1);
        held & check("noticed_redrawn_is_told", told > counted::MEASURED as u64)
    }

    /// A notice somebody keeps goes on saying what it said; one nobody keeps is written again.
    fn kept_notices(
        &self,
        component: &Gd<AbilitySystemComponent>,
        heard: &Rc<RefCell<Heard>>,
    ) -> bool {
        let mut component = component.clone();
        let signals = [
            "gameplay_event_received",
            "gameplay_effect_application_finished",
        ];
        let listening = listener(heard, 0);
        for signal in signals {
            component.connect(signal, &listening);
        }
        let event = StringName::from(crate::setup::STUNNED);
        let send = || component.bind().send_gameplay_event(event.clone(), 1.0);
        heard.borrow_mut().keeping = true;
        let mut done = send();
        heard.borrow_mut().keeping = false;
        let kept = heard.borrow_mut().kept.take();
        let Some(kept) = kept else {
            return check("a_kept_notice_is_not_written_again", false);
        };
        let entity = component.bind().entity();
        done &= entity.is_some_and(|entity| {
            with_world(|world| apply(world, entity, "Spark")).is_ok_and(|done| done)
        });
        let other = heard.borrow().last;
        let stayed = matches!(kept.bind().notice(), Notice::GameplayEvent(_))
            && kept.bind().event_tag() == event
            && other != kept.instance_id().to_i64();
        let mut held = check("a_kept_notice_is_not_written_again", done && stayed);
        drop(kept);
        let again = send() && {
            let first = heard.borrow().last;
            send() && heard.borrow().last == first
        };
        held &= check("a_released_notice_is_written_again", again);
        for signal in signals {
            component.disconnect(signal, &listening);
        }
        held
    }
}
