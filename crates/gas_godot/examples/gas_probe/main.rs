//! A game's library as small as it can be: it links the adapter, builds the
//! world and definitions in code and drives them from one node of its scene.
//! `tests/engine.rs` runs it in Godot and reads what it prints.

mod dash;
mod setup;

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

#[derive(GodotClass)]
#[class(init, base=Node)]
struct GasProbe {
    base: Base<Node>,
    held: bool,
    frames: u32,
    /// The entity an expiry heard during `_process` still found on its node.
    expired: Rc<Cell<bool>>,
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
        let node = hero.try_get_node_as::<dash::ProbeDash>("Dash");
        let mut held = check("a_scene_ability_is_granted", node.is_some());
        let started = with_world(|world| world.try_activate(handle, Default::default()));
        let ran = node.as_ref().is_some_and(|node| node.bind().runs() == 1);
        held &= check("a_scene_ability_runs", matches!(started, Ok(Ok(_))) && ran);
        let _ = with_world(|world| world.remove_ability(handle, RemovalPolicy::CancelImmediately));
        let leaving = node.is_some_and(|node| node.is_queued_for_deletion());
        held & check("a_removed_scene_ability_leaves_the_scene", leaving)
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
        self.expiry();
        self.held = held;
    }

    fn process(&mut self, _delta: f64) {
        self.frames += 1;
        let expired = self.expired.get();
        if !expired && self.frames < 600 {
            return;
        }
        let mut held = self.held && check("an_effect_expires_as_frames_pass", expired);
        held &= self.disposal();
        check("probe_passed", held);
        let mut tree = self.base().get_tree();
        tree.quit_ex().exit_code(i32::from(!held)).done();
        self.base_mut().set_process(false);
    }
}
