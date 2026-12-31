//! A game's library for the edges of the adapter: nodes freed under it and
//! calls made from inside the network. `tests/edges.rs` runs it in Godot.
//! Each case has a world of its own and a frame of its own, so that one that
//! panics fails alone.

mod findings;
mod freed;
mod network;

use gas_core::identity::EntityId;
use gas_core::library::Library;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, ActivationContext, EntitySetup, Flow, GrantOptions,
    Limits, NetExecutionPolicy, Task, World, WorldConfig,
};
use gas_godot::{AbilitySystemComponent, engine_stream, library, with_world};
use godot::classes::{INode, Node};
use godot::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const EVENT: &str = "Event.Probe";

thread_local! {
    /// The task the next run of `Runner` starts.
    static NEXT: RefCell<Option<Rc<dyn Task>>> = const { RefCell::new(None) };
}

struct Probe;

// The engine requires the registration of a library to be an `unsafe` trait
// implementation.
#[gdextension]
unsafe impl ExtensionLibrary for Probe {
    fn on_stage_deinit(stage: InitStage) {
        if stage == InitStage::Scene {
            gas_godot::shutdown();
        }
    }
}

struct Runner;

impl Ability for Runner {
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow {
        if let Some(task) = NEXT.take() {
            let _ = cx.run(task);
        }
        Flow::Waiting
    }
}

fn ability(policy: NetExecutionPolicy) -> AbilityDefinition {
    let mut made = AbilityDefinition::new(Rc::new(|| Some(Box::new(Runner) as Box<dyn Ability>)));
    made.net_execution_policy = policy;
    made
}

fn definitions() -> Option<Library> {
    let mut made = Library::default();
    for (name, policy) in [
        ("Runner", NetExecutionPolicy::LocalOnly),
        ("Local", NetExecutionPolicy::LocalOnly),
        ("Guessed", NetExecutionPolicy::LocalPredicted),
        ("Guarded", NetExecutionPolicy::ServerOnly),
    ] {
        made.ability(name, ability(policy)).ok()?;
    }
    Some(made)
}

/// A world with nothing in it, in place of the one before.
fn fresh_world() -> bool {
    gas_godot::shutdown();
    NEXT.set(None);
    let mut tags = TagDeclarations::default();
    if tags.add(EVENT).is_err() {
        return false;
    }
    let Ok(table) = TagTable::build(&tags) else {
        return false;
    };
    let world = World::new(WorldConfig {
        limits: Limits::default(),
        table,
        random: Box::new(engine_stream()),
    });
    let (Ok(world), Some(library)) = (world, definitions()) else {
        return false;
    };
    gas_godot::install(world, library).is_ok()
}

/// An entity with no body.
fn bare() -> Option<EntityId> {
    let spawned = with_world(|world| world.spawn(&EntitySetup::default()));
    spawned.ok()?.ok()
}

/// Start `task` from an ability of `entity`. Whether the ability ran.
fn run_task(entity: EntityId, task: Rc<dyn Task>) -> bool {
    let Some(definition) = library().and_then(|library| library.find_ability("Runner").cloned())
    else {
        return false;
    };
    NEXT.set(Some(task));
    let ran = with_world(|world| {
        let handle = world.grant(entity, &definition, GrantOptions::default());
        let Ok(handle) = handle else {
            return false;
        };
        world
            .try_activate(handle, ActivationContext::default())
            .is_ok()
    });
    ran == Ok(true) && NEXT.take().is_none()
}

fn check(name: &str, holds: bool) -> bool {
    let line = [if holds { "ok " } else { "FAIL " }, name].concat();
    godot::global::print(&[GString::from(&line).to_variant()]);
    holds
}

type Case = (&'static str, fn(&mut EdgeProbe) -> bool);

const CASES: [Case; 17] = [
    (
        "a_spawn_with_no_parent_makes_nothing",
        EdgeProbe::spawn_alone,
    ),
    ("a_spawn_into_a_freed_node_aborts", EdgeProbe::spawn_freed),
    (
        "a_reticle_with_no_parent_is_not_made",
        EdgeProbe::reticle_alone,
    ),
    (
        "a_reticle_into_a_freed_node_is_not_made",
        EdgeProbe::reticle_freed,
    ),
    ("a_freed_reticle_is_not_followed", EdgeProbe::reticle_gone),
    ("what_was_freed_is_not_given_back", EdgeProbe::given_back),
    ("an_aim_with_a_freed_source_is_empty", EdgeProbe::aim_freed),
    ("a_freed_mixer_plays_nothing", EdgeProbe::mixer_freed),
    (
        "a_call_from_the_network_is_not_run_alone",
        EdgeProbe::asked_at_work,
    ),
    ("a_close_or_open_at_work_is_kept", EdgeProbe::opened_at_work),
    ("an_ability_granted_twice_is_held", EdgeProbe::granted_twice),
    (
        "the_games_network_is_not_replaced",
        EdgeProbe::games_network_kept,
    ),
    (
        "the_network_runs_with_no_component",
        EdgeProbe::pumped_alone,
    ),
    ("an_unknown_overlay_page_is_said", EdgeProbe::unknown_page),
    (
        "a_cue_timer_is_not_a_method",
        EdgeProbe::cue_timer_is_private,
    ),
    ("cue_arguments_are_the_cores", EdgeProbe::cue_arguments),
    // Last: it answers a frame later.
    ("a_close_from_a_packet_stops_the_rest", EdgeProbe::packets),
];

#[derive(GodotClass)]
#[class(init, base=Node)]
struct EdgeProbe {
    base: Base<Node>,
    frames: usize,
    passed: usize,
    /// What the last case waits a frame for.
    awaited: Option<network::Awaited>,
    /// Told when the cue with no delay has ended by itself.
    cue_ended: Option<Rc<Cell<bool>>>,
}

impl EdgeProbe {
    /// A component under this node, with its entity.
    fn component(&mut self) -> Option<(Gd<AbilitySystemComponent>, EntityId)> {
        let component = AbilitySystemComponent::new_alloc();
        self.base_mut().add_child(&component);
        let entity = component.bind().entity()?;
        Some((component, entity))
    }
}

#[godot_api]
impl INode for EdgeProbe {
    fn process(&mut self, _delta: f64) {
        let at = self.frames;
        self.frames += 1;
        if let Some((name, case)) = CASES.get(at) {
            let held = fresh_world() && case(self);
            // The last one answers a frame later.
            if self.awaited.is_none() {
                self.passed += usize::from(check(name, held));
            }
            return;
        }
        // A component added in one frame pumps in the next at the latest.
        if at < CASES.len() + 2 {
            return;
        }
        if let Some(awaited) = self.awaited.take() {
            let held = self.packets_heard(awaited);
            self.passed += usize::from(check("a_close_from_a_packet_stops_the_rest", held));
        }
        let ended = self.cue_ended.take().is_some_and(|ended| ended.get());
        let ended = check("a_cue_with_no_delay_ends_by_itself", ended);
        let held = check("probe_passed", self.passed == CASES.len() && ended);
        let mut tree = self.base().get_tree();
        tree.quit_ex().exit_code(i32::from(!held)).done();
        self.base_mut().set_process(false);
    }
}
