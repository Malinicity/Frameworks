//! A game's library for the hooks of a cue: it declares a tag for each case,
//! binds a cue scene to it and plays it once and as a lasting one through GAS,
//! or places the node by hand. The child of each scene that takes the place of
//! hooks is a class of another library, named here only.
//! `crates/builder/tests/cue_hooks.rs` runs it in Godot and reads what is
//! printed.

mod allocations;

use gas_core::identity::{CueHandle, EntityId};
use gas_core::library::Library;
use gas_core::signals::CueParams;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::world::{Limits, World, WorldConfig};
use gas_godot::{
    AbilitySystemComponent, CueArgs, CueEffectSet, CueNotify, HOOKS_NODE, bind_cue, engine_stream,
    unbind_cue, with_world,
};
use godot::classes::{ClassDb, INode, Node, PackedScene};
use godot::global::Error;
use godot::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// Each cue, the class of the child that stands for its hooks and whether its
/// node is placed by hand, which keeps it in the tree when the cue is over.
const CASES: [(&str, Option<&str>, bool); 5] = [
    ("Cue.Bare", None, false),
    ("Cue.Asked", Some("CueAsks"), false),
    ("Cue.Hooked", Some("CueMarks"), false),
    ("Cue.Late", Some("CueLate"), false),
    ("Cue.Placed", Some("CueLate"), true),
];
const LOOP_GROUP: &str = "loop";
/// Long enough for the timers of a cue to run out.
const PAUSE: f64 = 0.45;

struct CueHostLibrary;

// The engine requires the registration of a library to be an `unsafe` trait
// implementation.
#[gdextension]
unsafe impl ExtensionLibrary for CueHostLibrary {
    fn on_stage_init(stage: InitStage) {
        if stage == InitStage::Scene {
            install();
        }
    }

    fn on_stage_deinit(stage: InitStage) {
        if stage == InitStage::Scene {
            gas_godot::shutdown();
        }
    }
}

fn world() -> Option<World> {
    let mut tags = TagDeclarations::default();
    for (tag, ..) in CASES {
        tags.add(tag).ok()?;
    }
    World::new(WorldConfig {
        limits: Limits::default(),
        table: TagTable::build(&tags).ok()?,
        random: Box::new(engine_stream()),
    })
    .ok()
}

fn install() {
    if let Some(world) = world()
        && gas_godot::install(world, Library::default()).is_err()
    {
        say("FAIL already_installed");
    }
}

fn say(line: &str) {
    godot::global::print(&[GString::from(line).to_variant()]);
}

fn set(haptics: &str) -> Gd<CueEffectSet> {
    let mut set = CueEffectSet::new_gd();
    set.set("haptics", &StringName::from(haptics).to_variant());
    set
}

fn packed(node: Gd<Node>) -> Option<Gd<PackedScene>> {
    let mut scene = PackedScene::new_gd();
    let held = scene.pack(&node);
    node.free();
    (held == Error::OK).then_some(scene)
}

/// A set that also spawns a node that stays until something takes it away.
fn leaving(haptics: &str) -> Option<Gd<CueEffectSet>> {
    let mut lasting = Node::new_alloc();
    lasting.add_to_group_ex(LOOP_GROUP).persistent(true).done();
    let lasting = packed(lasting)?;
    let mut set = set(haptics);
    let particles: Array<Gd<PackedScene>> = [lasting].into_iter().collect();
    set.set("particles", &particles.to_variant());
    Some(set)
}

fn cue_scene(hooks: Option<&str>) -> Option<Gd<PackedScene>> {
    let looping = leaving("looping")?;
    let removal = leaving("removal")?;
    let mut notify = CueNotify::new_alloc();
    {
        let mut held = notify.bind_mut();
        // Far past the two chained waits of a late hook, so that one long frame
        // of a busy machine does not destroy the cue between them.
        held.destroy_delay = 0.3;
        held.recurring_interval = 0.02;
        held.burst = Some(set("burst"));
        held.on_application = Some(set("applied"));
        held.looping = Some(looping);
        held.recurring = Some(set("again"));
        held.on_removal = Some(removal);
    }
    if let Some(class) = hooks {
        let made = ClassDb::singleton().instantiate(class);
        let mut child = made.try_to::<Gd<Node>>().ok()?;
        child.set_name(HOOKS_NODE);
        notify.add_child(&child);
        child.set_owner(&notify);
    }
    packed(notify.upcast())
}

/// How the lasting cue of a case is held.
#[derive(Clone)]
enum Playback {
    Gas(EntityId, CueHandle),
    Placed(Gd<CueNotify>),
}

#[derive(Clone, Default)]
enum Step {
    #[default]
    Begin,
    Playing(Playback),
    Removed(Option<Gd<CueNotify>>),
}

/// A counted class of this extension, which a graph of another library makes.
#[derive(GodotClass)]
#[class(init, base=RefCounted)]
struct CueNote {
    base: Base<RefCounted>,
}

#[derive(GodotClass)]
#[class(init, base=Node)]
struct CueHost {
    base: Base<Node>,
    case: usize,
    waited: f64,
    step: Step,
    again: Rc<Cell<u32>>,
}

impl CueHost {
    /// Print what each cue node plays, counting what recurs.
    fn listen(&mut self) {
        let again = Rc::clone(&self.again);
        let listener = Callable::from_fn("hear_cue_node", move |args: &[&Variant]| {
            let Some(Ok(cue)) = args.first().map(|node| node.try_to::<Gd<CueNotify>>()) else {
                return;
            };
            let again = Rc::clone(&again);
            let hear = Callable::from_fn("hear_mark", move |args: &[&Variant]| {
                let Some(mark) = args.first().map(|mark| mark.stringify().to_string()) else {
                    return;
                };
                if mark == "again" {
                    again.set(again.get() + 1);
                } else {
                    say(&["HAPTICS ", &mark].concat());
                }
            });
            let mut cue = cue.upcast::<Object>();
            // A node of the pool enters the tree again.
            if cue
                .get_signal_connection_list("haptics_requested")
                .is_empty()
            {
                cue.connect("haptics_requested", &hear);
            }
        });
        let tree = self.base().get_tree();
        tree.upcast::<Object>().connect("node_added", &listener);
    }

    fn held_loops(&self) -> usize {
        let tree = self.base().get_tree();
        tree.get_nodes_in_group(LOOP_GROUP).len()
    }

    fn begin(&mut self, tag: &str, hooks: Option<&str>) -> Option<(EntityId, CueHandle)> {
        say(&["CASE ", tag].concat());
        let scene = cue_scene(hooks)?;
        if !bind_cue(tag, &scene) {
            return None;
        }
        let mut component = self
            .base()
            .try_get_node_as::<AbilitySystemComponent>("Hero/AbilitySystemComponent")?;
        let entity = component.bind().entity()?;
        let name = StringName::from(tag).to_variant();
        let played = component.call("execute_gameplay_cue", &[name]);
        say(&["PLAYED ", &played.stringify().to_string()].concat());
        let handle = with_world(|world| {
            let tag = world.table().find(tag)?;
            world.add_cue(entity, CueParams::new(tag))
        });
        Some((entity, handle.ok().flatten()?))
    }

    fn place(&mut self, tag: &str, hooks: Option<&str>) -> Option<Gd<CueNotify>> {
        say(&["CASE ", tag].concat());
        let made = cue_scene(hooks)?.instantiate()?;
        let mut cue = made.try_cast::<CueNotify>().ok()?;
        self.base_mut().add_child(&cue);
        cue.bind_mut().begin_persistent(CueArgs::new_gd());
        Some(cue)
    }

    /// Take the lasting cue of a case away, and give the node to free later.
    fn remove(playback: Playback) -> Option<Gd<CueNotify>> {
        match playback {
            Playback::Gas(entity, handle) => {
                let removed = with_world(|world| world.remove_cue(entity, handle));
                if removed != Ok(true) {
                    say("FAIL the_cue_was_not_removed");
                }
                None
            }
            Playback::Placed(mut cue) => {
                cue.bind_mut().end_persistent(CueArgs::new_gd());
                Some(cue)
            }
        }
    }

    fn stop(&mut self) {
        self.base_mut().set_process(false);
        self.base().get_tree().quit();
    }
}

#[godot_api]
impl INode for CueHost {
    fn ready(&mut self) {
        self.listen();
    }

    fn process(&mut self, delta: f64) {
        let Some((tag, hooks, placed)) = CASES.get(self.case).copied() else {
            allocations::report(&mut self.base_mut(), say);
            say("CUE_HOST_DONE");
            self.stop();
            return;
        };
        self.waited += delta;
        match self.step.clone() {
            Step::Begin => {
                let playback = if placed {
                    self.place(tag, hooks).map(Playback::Placed)
                } else {
                    let begun = self.begin(tag, hooks);
                    begun.map(|(entity, handle)| Playback::Gas(entity, handle))
                };
                let Some(playback) = playback else {
                    say("FAIL the_cue_did_not_begin");
                    self.stop();
                    return;
                };
                self.step = Step::Playing(playback);
                self.waited = 0.0;
            }
            Step::Playing(playback) if self.waited >= PAUSE => {
                let recurred = self.again.replace(0) > 0;
                let held = self.held_loops();
                say(&["RECURRED ", bit(recurred), " HELD ", &held.to_string()].concat());
                let node = Self::remove(playback);
                self.again.set(0);
                self.step = Step::Removed(node);
                self.waited = 0.0;
            }
            // What the removal left, once its timers have run out.
            Step::Removed(node) if self.waited >= PAUSE => {
                let (held, again) = (self.held_loops(), self.again.replace(0));
                say(&["LEFT ", &held.to_string(), " ", &again.to_string()].concat());
                unbind_cue(tag);
                if let Some(mut node) = node {
                    node.queue_free();
                }
                self.case += 1;
                self.step = Step::Begin;
            }
            _ => {}
        }
    }
}

fn bit(held: bool) -> &'static str {
    if held { "true" } else { "false" }
}
