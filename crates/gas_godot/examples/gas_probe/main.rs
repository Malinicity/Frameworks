//! A game's library as small as it can be: it links the adapter, builds the
//! world and definitions in code and drives them from one node of its scene.
//! `tests/engine.rs` runs it in Godot and reads what it prints.

mod at_work;
mod called;
mod clocks;
mod counted;
mod cued;
mod dash;
mod mapped;
mod noticed;
mod released;
mod save;
mod setup;

use gas_core::identity::EntityId;
use gas_core::world::{ActorInfo, GrantOptions, RemovalPolicy};
use gas_godot::{AbilitySystemComponent, component_of, find_for_node, library, with_world};
use godot::classes::{INode, Node};
use godot::prelude::*;
use setup::{HEALTH, STUNNED};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

type Heard = Rc<RefCell<Vec<String>>>;

struct Probe;

// The engine requires the registration of a library to be an `unsafe` trait
// implementation.
#[gdextension]
unsafe impl ExtensionLibrary for Probe {
    fn on_stage_init(stage: InitStage) {
        if stage == InitStage::Scene {
            setup::install();
        }
    }

    fn on_stage_deinit(stage: InitStage) {
        if stage == InitStage::Scene {
            gas_godot::shutdown();
        }
    }
}

fn check(name: &str, holds: bool) -> bool {
    let line = [if holds { "ok " } else { "FAIL " }, name].concat();
    godot::global::print(&[GString::from(&line).to_variant()]);
    holds
}

fn health(component: &Gd<AbilitySystemComponent>) -> Option<f64> {
    let entity = component.bind().entity()?;
    let read = with_world(|world| world.attributes(entity)?.current(HEALTH));
    read.ok().flatten()
}

fn apply(component: &Gd<AbilitySystemComponent>, name: &str) {
    let Some(entity) = component.bind().entity() else {
        return;
    };
    let Some(effect) = library().and_then(|library| library.find_effect(name).cloned()) else {
        return;
    };
    let _ = with_world(|world| world.apply(entity, None, &effect, 1.0));
}

fn stun(component: &Gd<AbilitySystemComponent>, held: bool) {
    let Some(entity) = component.bind().entity() else {
        return;
    };
    let _ = with_world(|world| {
        let Some(tag) = world.table().find(STUNNED) else {
            return;
        };
        if held {
            world.add_tag(entity, tag);
        } else {
            world.remove_tag(entity, tag);
        }
    });
}

fn disposed(entity: Option<EntityId>) -> bool {
    entity.is_some_and(|entity| {
        component_of(entity).is_none() && with_world(|world| !world.contains(entity)) == Ok(true)
    })
}

/// Out of its parent, and its memory still there.
fn detached(component: &Gd<AbilitySystemComponent>) -> bool {
    component.is_instance_valid()
        && component.is_queued_for_deletion()
        && component.get_parent().is_none()
}

#[derive(GodotClass)]
#[class(init, base=Node)]
struct GasProbe {
    /// Freed from under their own signals, gone by a later frame.
    freed: Vec<(Gd<AbilitySystemComponent>, Option<EntityId>)>,
    /// Other nodes freed from under their own code, gone by a later frame.
    gone: Vec<Gd<Node>>,
    base: Base<Node>,
    held: bool,
    frames: u32,
    /// The entity an expiry heard during `_process` still found on its node.
    expired: Rc<Cell<bool>>,
    /// The frames counted while a cue lasts.
    frames_of_a_cue: cued::Frames,
}

impl GasProbe {
    fn component(&self, path: &str) -> Gd<AbilitySystemComponent> {
        self.base().get_node_as::<AbilitySystemComponent>(path)
    }

    /// Signals arrive, a handler works on the world it was told from, and the
    /// node it frees leaves the world.
    fn signals(&self) -> bool {
        let hero = self.component("Hero/AbilitySystemComponent");
        let foe = self.component("Foe/AbilitySystemComponent");
        let heard: Heard = Heard::default();
        let (log, target) = (Rc::clone(&heard), foe.clone());
        hero.signals().tag_added().connect(move |tag| {
            log.borrow_mut().push(tag.to_string());
            apply(&target, "Strike");
        });
        let log = Rc::clone(&heard);
        foe.signals()
            .attribute_changed()
            .connect(move |name, old, new, _| {
                let said = [
                    name.to_string(),
                    (old as i64).to_string(),
                    (new as i64).to_string(),
                ];
                log.borrow_mut().push(said.join(" "));
            });
        let log = Rc::clone(&heard);
        foe.signals()
            .gameplay_effect_application_finished()
            .connect(move |_| log.borrow_mut().push("applied".into()));
        stun(&hero, true);
        let order = *heard.borrow() == ["State.Stunned", "Health 100 90", "applied"];
        let mut held = check("signals_arrive_in_the_order_of_the_world", order);
        held &= check("a_handler_works_on_the_world", health(&foe) == Some(90.0));
        let entity = foe.bind().entity();
        let target = foe.clone();
        hero.signals()
            .tag_removed()
            .connect(move |_| target.clone().free());
        stun(&hero, false);
        let gone = entity.is_some_and(|entity| {
            component_of(entity).is_none()
                && with_world(|world| !world.contains(entity)) == Ok(true)
        });
        held & check("a_handler_may_free_another_component", gone)
    }

    /// A handler told from inside a handler may work on the world again, as
    /// deep as the signals go; a call from inside a call that holds the world
    /// is refused, and the world is whole afterwards.
    fn reentry(&self) -> bool {
        let third = self.component("Third/AbilitySystemComponent");
        let heard: Heard = Heard::default();
        let (log, again) = (Rc::clone(&heard), third.clone());
        third.signals().tag_added().connect(move |_| {
            log.borrow_mut().push("added".into());
            apply(&again, "Strike");
        });
        let (log, again) = (Rc::clone(&heard), third.clone());
        third
            .signals()
            .attribute_changed()
            .connect(move |name, old, new, _| {
                let said = [
                    name.to_string(),
                    (old as i64).to_string(),
                    (new as i64).to_string(),
                ];
                log.borrow_mut().push(said.join(" "));
                stun(&again, true);
            });
        let (log, again) = (Rc::clone(&heard), third.clone());
        third
            .signals()
            .tag_count_changed()
            .connect(move |_, count| {
                let read = health(&again).map_or(-1, |held| held as i64);
                log.borrow_mut()
                    .push([count.to_string(), read.to_string()].join(" "));
            });
        stun(&third, true);
        let order = *heard.borrow() == ["added", "Health 100 90", "2 90", "1 90"];
        let mut held = check("a_handler_told_from_a_handler_works_on_the_world", order);
        let nested = with_world(|_| with_world(|_| ()).is_err());
        held &= check("a_call_inside_a_call_is_refused", nested == Ok(true));
        held & check(
            "the_world_is_whole_after_the_chain",
            health(&third) == Some(90.0),
        )
    }

    fn actors(&self) -> bool {
        let hero = self.component("Hero/AbilitySystemComponent");
        let mut body = self.base().get_node_as::<Node>("Hero");
        let found = find_for_node(&body);
        let mut held = check(
            "the_component_of_a_body_is_found",
            found == Some(hero.clone()),
        );
        let entity = hero.bind().entity();
        body.remove_child(&hero);
        body.add_child(&hero);
        let kept = hero.bind().entity() == entity && health(&hero) == Some(100.0);
        held &= check("leaving_the_tree_keeps_the_entity", kept);
        let moved: Heard = Heard::default();
        let log = Rc::clone(&moved);
        hero.signals()
            .ability_actor_info_changed()
            .connect(move |old, new| {
                let names = [old, new].map(|node| node.map(|node| node.get_name().to_string()));
                log.borrow_mut().extend(names.into_iter().flatten());
            });
        let new_body = gas_godot::actor(&self.base().get_node_as::<Node>("Foe"));
        if let Some(entity) = entity {
            let info = ActorInfo::new(Some(gas_godot::actor(&body)), Some(new_body), None);
            let _ = with_world(|world| world.bind_actor(entity, info));
        }
        held & check("a_new_body_is_told", *moved.borrow() == ["Hero", "Foe"])
    }

    fn abilities(&self) -> bool {
        let hero = self.component("Hero/AbilitySystemComponent");
        let entity = hero.bind().entity();
        let definition = library().and_then(|library| library.find_ability("Dash").cloned());
        let (Some(entity), Some(definition)) = (entity, definition) else {
            return check("a_scene_ability_is_granted", false);
        };
        let granted = with_world(|world| world.grant(entity, &definition, GrantOptions::default()));
        let Ok(Ok(handle)) = granted else {
            return check("a_scene_ability_is_granted", false);
        };
        let node = hero.try_get_node_as::<dash::ProbeDash>("Abilities/Dash");
        let mut held = check("a_scene_ability_is_granted", node.is_some());
        let kept = Rc::new(std::cell::RefCell::new(None));
        let held_notice = Rc::clone(&kept);
        hero.signals()
            .ability_activated()
            .connect(move |notice| *held_notice.borrow_mut() = Some(notice));
        let started = with_world(|world| world.try_activate(handle, Default::default()));
        let ran = node.as_ref().is_some_and(|node| node.bind().runs() == 1);
        held &= check("a_scene_ability_runs", matches!(started, Ok(Ok(_))) && ran);
        let _ = with_world(|world| world.remove_ability(handle, RemovalPolicy::CancelImmediately));
        let leaving = node.is_some_and(|node| node.is_queued_for_deletion());
        // The grant is gone by now: the kept notice still names what was activated.
        let named = kept.take().map(|notice| notice.bind().ability_name());
        held &= check("an_activation_is_named", named == Some("Dash".into()));
        held & check("a_removed_scene_ability_leaves_the_scene", leaving)
    }

    /// What a graph asks before it offers an action, and what a gameplay event
    /// says of itself.
    fn questions(&self) -> bool {
        let hero = self.component("Hero/AbilitySystemComponent");
        let asks = |name: &str| hero.bind().can_activate_ability(name.into());
        let granted =
            hero.bind().grant_ability("Dash".into()) && hero.bind().grant_ability("Leap".into());
        let told = asks("Dash") && !asks("Leap");
        let left =
            hero.bind().remove_ability("Dash".into()) && hero.bind().remove_ability("Leap".into());
        let mut held = check(
            "an_ability_says_whether_it_would_activate",
            granted && told && left,
        );
        let heard: Heard = Heard::default();
        let log = Rc::clone(&heard);
        hero.signals()
            .gameplay_event_received()
            .connect(move |notice| {
                let notice = notice.bind();
                let said = [
                    notice.notice_kind().to_string(),
                    notice.event_tag().to_string(),
                ];
                log.borrow_mut().push(said.join(" "));
            });
        let sent = hero.bind().send_gameplay_event(STUNNED.into(), 1.0);
        let said = *heard.borrow() == ["gameplay_event State.Stunned"];
        held &= check("a_gameplay_event_says_its_tag", sent && said);
        held
    }

    /// A cooldown is read, shortened and cleared by the name of its ability.
    fn cooldowns(&self) -> bool {
        let hero = self.component("Hero/AbilitySystemComponent");
        let name = || StringName::from("Charge");
        let granted = hero.bind().grant_ability(name());
        apply(&hero, "Cooling");
        let asc = hero.bind();
        let read = asc.cooldown_remaining(name()) == 8.0
            && asc.cooldown_duration(name()) == 8.0
            && asc.cooldown_turns(name()) == 0;
        let free = check("named_reads_allocate_nothing", counted::reading(&asc) == 0);
        let cut = asc.reduce_cooldown(name(), 4.0)
            && !asc.reduce_cooldown_turns(name(), 1)
            && asc.cooldown_remaining(name()) == 4.0
            && asc.cooldown_duration(name()) == 8.0;
        let cleared = asc.reset_cooldown(name())
            && !asc.reset_cooldown(name())
            && asc.cooldown_remaining(name()) == 0.0;
        drop(asc);
        let left = hero.bind().remove_ability(name());
        check(
            "a_cooldown_is_read_cut_and_cleared",
            granted && read && free && cut && cleared && left,
        )
    }

    /// Turns pass only when the component is told, one when no count is given.
    fn turns(&self) -> bool {
        let mut hero = self.component("Hero/AbilitySystemComponent");
        apply(&hero, "Stance");
        let holds =
            |component: &Gd<AbilitySystemComponent>| component.bind().has_effect("Stance".into());
        let spent = |said: Variant| matches!(said.try_to::<bool>(), Ok(true));
        let refused = !spent(hero.call("advance_turn", &[0.to_variant()]));
        let first = spent(hero.call("advance_turn", &[])) && holds(&hero);
        let second = spent(hero.call("advance_turn", &[1.to_variant()])) && !holds(&hero);
        check("the_component_spends_turns", refused && first && second)
    }

    /// The component advances its own entity, and a handler told from there
    /// may still ask the component.
    fn expiry(&self) {
        let hero = self.component("Hero/AbilitySystemComponent");
        let (heard, source) = (Rc::clone(&self.expired), hero.clone());
        hero.signals()
            .active_effect_removed()
            .connect(move |_| heard.set(source.bind().entity().is_some()));
        apply(&hero, "Brief");
    }

    /// A listener may move the component that tells it, free it or free its
    /// body: the component leaves at once and its memory outlasts the signal.
    fn own_signal(&mut self) -> bool {
        let told = self.component("Told/AbilitySystemComponent");
        let (mut body, again) = (self.base().get_node_as::<Node>("Told"), told.clone());
        told.signals().tag_added().connect(move |_| {
            body.remove_child(&again);
            body.add_child(&again);
            again.clone().free();
            // As a second listener would, with `DestroyComponent` again.
            again.clone().free();
        });
        let entity = told.bind().entity();
        stun(&told, true);
        let mut held = check(
            "a_listener_may_free_the_component_that_tells_it",
            detached(&told) && disposed(entity),
        );
        self.freed.push((told, entity));

        let told = self.component("Gone/AbilitySystemComponent");
        let body = self.base().get_node_as::<Node>("Gone");
        told.signals()
            .tag_added()
            .connect(move |_| body.clone().free());
        let entity = told.bind().entity();
        stun(&told, true);
        held &= check(
            "a_listener_may_free_its_body",
            detached(&told) && disposed(entity),
        );
        self.freed.push((told, entity));

        // The signal comes from a call of the component, which holds it: the
        // entity leaves when the object does.
        let told = self.component("Called/AbilitySystemComponent");
        let body = self.base().get_node_as::<Node>("Called");
        told.signals()
            .tag_added()
            .connect(move |_| body.clone().free());
        let entity = told.bind().entity();
        told.bind().add_loose_tag(STUNNED.into());
        held &= check("a_body_may_be_freed_during_a_call", detached(&told));
        self.freed.push((told, entity));
        held
    }

    fn disposal(&self) -> bool {
        let hero = self.component("Hero/AbilitySystemComponent");
        let entity = hero.bind().entity();
        hero.free();
        let gone =
            entity.is_some_and(|entity| with_world(|world| !world.contains(entity)) == Ok(true));
        check("freeing_the_component_disposes_the_entity", gone)
    }
}

#[godot_api]
impl INode for GasProbe {
    fn ready(&mut self) {
        let mut held = check("the_component_spawns_with_its_sets", {
            health(&self.component("Hero/AbilitySystemComponent")) == Some(100.0)
        });
        held &= self.reentry();
        held &= self.signals();
        held &= self.actors();
        held &= self.abilities();
        held &= self.turns();
        held &= self.questions();
        held &= self.cooldowns();
        held &= self.records();
        held &= self.own_signal();
        held &= self.at_work();
        held &= self.noticed();
        held &= self.cued();
        held &= self.called();
        held &= self.mapped();
        held &= self.released();
        self.expiry();
        self.held = held;
    }

    fn process(&mut self, _delta: f64) {
        self.frames += 1;
        let expired = self.expired.get();
        if !expired && self.frames < 600 {
            return;
        }
        let Some(counted) = self.cue_frames() else {
            return;
        };
        let mut held = self.held && check("an_effect_expires_as_frames_pass", expired) && counted;
        let gone = self
            .freed
            .iter()
            .all(|(node, entity)| !node.is_instance_valid() && disposed(*entity))
            && self.gone.iter().all(|node| !node.is_instance_valid());
        held &= check("what_was_freed_is_gone_by_a_later_frame", gone);
        held &= self.disposal();
        check("probe_passed", held);
        let mut tree = self.base().get_tree();
        tree.quit_ex().exit_code(i32::from(!held)).done();
        self.base_mut().set_process(false);
    }
}
