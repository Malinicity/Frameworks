//! A game's library with state trees, run four ways: with no content of the
//! other cores, where listeners call back into the runner; with them, where the
//! tree talks, pays and starts a quest; with them, where listeners call back
//! into the cores; and looking for a place in a 3D world. `tests/engine.rs`
//! runs it in Godot and reads what it prints.

mod alone;
mod cast;
mod cost;
mod drive;
mod leaving;
mod look;
mod needs;
mod prey;
mod reentry;
mod replaced;
mod reports;
mod said;
mod seeded;
mod trade;
mod twins;
mod watch;
mod written {
    include!("../../../states_core/tests/generated/trees.rs");
}

use drive::tick;
use gas_core::library::Library;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::world::{Limits, World, WorldConfig};
use gas_godot::{AbilitySystemComponent, engine_stream, with_world};
use godot::classes::{INode, Node};
use godot::prelude::*;
use states_godot::StateTreeRunner;
use std::cell::{Cell, RefCell};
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

/// Which of the runs this is.
fn looking() -> bool {
    std::env::var_os("STATES_CHECK_LOOK").is_some()
}

/// Where the run that measures the probes writes, when it is that run.
fn costing() -> Option<String> {
    let into = std::env::var_os("STATES_CHECK_COST")?;
    Some(into.to_string_lossy().into_owned())
}

fn trading() -> bool {
    std::env::var_os("STATES_CHECK_TRADE").is_some()
}

fn hunting() -> bool {
    std::env::var_os("STATES_CHECK_PREY").is_some()
}

fn asking_alone() -> bool {
    std::env::var_os("STATES_CHECK_ALONE").is_some()
}

fn saying() -> bool {
    std::env::var_os("STATES_CHECK_SAID").is_some()
}

fn calling_back() -> bool {
    std::env::var_os("STATES_CHECK_REENTRY").is_some()
}

fn casting() -> bool {
    std::env::var_os("STATES_CHECK_CAST").is_some()
}

/// The world and the trees, as a game installs them.
fn install() -> Option<()> {
    let mut tags = TagDeclarations::default();
    written::state_tags(&mut tags)?;
    written::tags(&mut tags)?;
    if calling_back() {
        return reentry::install(tags);
    }
    if casting() {
        return cast::install(tags);
    }
    let world = World::new(WorldConfig {
        limits: Limits::default(),
        table: TagTable::build(&tags).ok()?,
        random: Box::new(engine_stream()),
    })
    .ok()?;
    if trading() {
        return trade::install(world);
    }
    if saying() {
        let mut library = Library::default();
        written::declare(&mut library, &TagTable::build(&tags).ok()?)?;
        return said::install(world, library);
    }
    if looking() {
        return look::install(world);
    }
    if asking_alone() {
        return alone::install(world);
    }
    if hunting() {
        return prey::install(world);
    }
    let mut library = Library::default();
    written::declare(&mut library, &TagTable::build(&tags).ok()?)?;
    gas_godot::install(world, library).ok()?;
    reports::install();
    Some(())
}

pub(crate) fn check(name: &str, holds: bool) -> bool {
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
    look: look::Look,
    cost: cost::Cost,
    alone: alone::Alone,
}

async fn alone(root: &Gd<Node>) -> bool {
    let mut runner = root.get_node_as::<StateTreeRunner>("Hero/Runner");
    let hero = root.get_node_as::<AbilitySystemComponent>("Hero/AbilitySystemComponent");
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
    tick(&mut runner, 1).await;
    held &= check("an_event_moves_the_tree", active(&runner) == "Attack");
    let heard = *seen.borrow() == ["Idle=Idle", "Attack=Attack"];
    held &= check("a_listener_may_ask_from_inside_a_signal", heard);
    let saved = runner.bind().save_state();
    runner.bind_mut().stop();
    // The restore adds the tag of the combat, and whoever hears it posts
    // an event while the tree is still restoring.
    let posts_only = Rc::new(Cell::new(false));
    let quiet = Rc::clone(&posts_only);
    let mut inside = runner.clone();
    hero.signals().tag_added().connect(move |tag| {
        let tag = tag.to_string();
        if tag == "State.Combat" {
            inside.bind_mut().post_event("Die".into());
            // An answer given now waits until the restore has been told.
            if !quiet.get() {
                inside.bind_mut().complete_task("Swing".into(), true);
            }
        }
    });
    // Asked to save while that answer waits.
    let busy = Rc::new(Cell::new(false));
    let (said, inside) = (Rc::clone(&busy), runner.clone());
    runner.signals().state_changed().connect(move |name| {
        if name == "Attack" {
            let empty = inside.bind().save_state().is_empty();
            said.set(empty && inside.bind().record_refusal() == "busy");
        }
    });
    let restored = runner.bind_mut().restore_state(saved.clone());
    held &= check("a_restore_lands_where_it_saved", restored);
    held &= check("an_answer_not_yet_taken_is_not_saved", busy.get());
    tick(&mut runner, 1).await;
    let dead = active(&runner) == "Dead";
    held &= check("what_was_heard_while_restoring_is_not_late", dead);
    // An event posted while it acts is not in the run yet either.
    runner.bind_mut().stop();
    posts_only.set(true);
    busy.set(false);
    held &= check(
        "a_second_restore_lands",
        runner.bind_mut().restore_state(saved),
    );
    held & check("an_event_not_yet_taken_is_not_saved", busy.get())
}

#[godot_api]
impl INode for StatesCheck {
    fn ready(&mut self) {
        if looking() || costing().is_some() || asking_alone() {
            return;
        }
        let root = self.base().clone().upcast::<Node>();
        godot::task::spawn(async move {
            let held = if trading() {
                trade::drive(&root).await
            } else if saying() {
                said::drive(&root).await
            } else if calling_back() {
                reentry::drive(&root).await
            } else if casting() {
                cast::drive(&root).await
            } else if hunting() {
                prey::drive(root.clone()).await
            } else {
                let first = alone(&root).await;
                reports::drive(&root).await && first
            };
            check("states_passed", held);
        });
    }

    fn physics_process(&mut self, _delta: f64) {
        if let Some(into) = costing() {
            let root = self.base().clone().upcast::<Node>();
            if let Some(held) = self.cost.step(&root, &into) {
                check("states_passed", held);
            }
            return;
        }
        if asking_alone() {
            let root = self.base().clone().upcast::<Node>();
            if let Some(held) = self.alone.step(&root) {
                check("states_passed", held);
            }
            return;
        }
        if !looking() {
            return;
        }
        let root = self.base().clone().upcast::<Node>();
        if let Some(held) = self.look.step(&root) {
            check("states_passed", held);
        }
    }
}
