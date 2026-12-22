//! A game's library with state trees, run two ways: with no content of the
//! other cores, where listeners call back into the runner, and with them, where
//! the tree talks, pays and starts a quest. `tests/engine.rs` runs it in Godot
//! and reads what it prints.

mod trade;
mod written {
    include!("../../../states_core/tests/generated/trees.rs");
}

use gas_core::library::Library;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::world::{Limits, World, WorldConfig};
use gas_godot::{AbilitySystemComponent, GodotRandom, with_world};
use godot::classes::{INode, Node};
use godot::prelude::*;
use states_godot::StateTreeRunner;
use std::cell::RefCell;
use std::rc::Rc;

struct Check;

// The engine requires the registration of a library to be an `unsafe` trait
// implementation.
#[gdextension]
unsafe impl ExtensionLibrary for Check {
    fn on_stage_init(stage: InitStage) {
        if stage == InitStage::Scene && install().is_none() {
            godot::global::push_error(&["The check could not be installed.".to_variant()]);
        }
    }

    fn on_stage_deinit(stage: InitStage) {
        if stage == InitStage::Scene {
            states_godot::forget();
            gas_godot::shutdown();
        }
    }
}

/// Which of the two runs this is.
fn trading() -> bool {
    std::env::var_os("STATES_CHECK_TRADE").is_some()
}

/// The world and the trees, as a game installs them.
fn install() -> Option<()> {
    let mut tags = TagDeclarations::default();
    written::state_tags(&mut tags)?;
    let world = World::new(WorldConfig {
        limits: Limits::default(),
        table: TagTable::build(&tags).ok()?,
        random: Box::new(GodotRandom),
    })
    .ok()?;
    if trading() {
        return trade::install(world);
    }
    gas_godot::install(world, Library::default()).ok()?;
    states_godot::install(written::TREES);
    Some(())
}

fn check(name: &str, holds: bool) -> bool {
    let line = [if holds { "ok " } else { "FAIL " }, name].concat();
    godot::global::print(&[GString::from(&line).to_variant()]);
    holds
}

fn active(runner: &Gd<StateTreeRunner>) -> String {
    runner.bind().active_state().to_string()
}

#[derive(GodotClass)]
#[class(init, base=Node)]
struct StatesCheck {
    base: Base<Node>,
}

impl StatesCheck {
    fn drive(&self) -> bool {
        let mut runner = self.base().get_node_as::<StateTreeRunner>("Hero/Runner");
        let hero = self
            .base()
            .get_node_as::<AbilitySystemComponent>("Hero/AbilitySystemComponent");
        // What a listener saw when it asked from inside a signal.
        let seen: Rc<RefCell<Vec<String>>> = Rc::default();
        let (log, inside) = (Rc::clone(&seen), runner.clone());
        runner.signals().state_changed().connect(move |name| {
            let said = [name.to_string(), active(&inside)].join("=");
            log.borrow_mut().push(said);
        });
        let mut inside = runner.clone();
        runner.signals().task_started().connect(move |name| {
            // Heard here, the answer reaches the tree for its next tick.
            inside.bind_mut().complete_task(name, true);
        });
        let started = runner.bind_mut().start();
        let mut held = check("a_runner_starts_with_no_other_core", started);
        let entity = hero.bind().entity();
        let armed = entity.is_some_and(|entity| {
            let added = with_world(|world| {
                let tag = world.table().find("Can.Fight")?;
                world.add_tag(entity, tag);
                Some(())
            });
            matches!(added, Ok(Some(())))
        });
        held &= check("the_actor_may_fight", armed);
        runner.bind_mut().post_event("Engage".into());
        runner.bind_mut().tick_tree(0.1);
        held &= check("an_event_moves_the_tree", active(&runner) == "Attack");
        let heard = *seen.borrow() == ["Idle=Idle", "Attack=Attack"];
        held &= check("a_listener_may_ask_from_inside_a_signal", heard);
        let saved = runner.bind().save_state();
        runner.bind_mut().stop();
        // The restore adds the tag of the combat, and whoever hears it posts
        // an event while the tree is still restoring.
        let mut inside = runner.clone();
        hero.signals().tag_added().connect(move |tag| {
            let tag = tag.to_string();
            if tag == "State.Combat" {
                inside.bind_mut().post_event("Die".into());
            }
        });
        let restored = runner.bind_mut().restore_state(saved);
        held &= check("a_restore_lands_where_it_saved", restored);
        runner.bind_mut().tick_tree(0.1);
        let dead = active(&runner) == "Dead";
        held & check("what_was_heard_while_restoring_is_not_late", dead)
    }
}

#[godot_api]
impl INode for StatesCheck {
    fn ready(&mut self) {
        let held = if trading() {
            trade::drive(&self.base())
        } else {
            self.drive()
        };
        check("states_passed", held);
    }
}
