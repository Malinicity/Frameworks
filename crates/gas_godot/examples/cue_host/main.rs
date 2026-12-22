//! A game's library for the hooks of a cue: it declares three cue tags, binds a
//! cue scene to each and plays it once and as a lasting one through GAS. The
//! child of each scene that takes the place of hooks is a class of another
//! library, named here only. `crates/builder/tests/cue_hooks.rs` runs it in
//! Godot and reads what is printed.

use gas_core::identity::{CueHandle, EntityId};
use gas_core::library::Library;
use gas_core::signals::CueParams;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::world::{Limits, World, WorldConfig};
use gas_godot::{
    AbilitySystemComponent, CueEffectSet, CueNotify, GodotRandom, HOOKS_NODE, bind_cue, unbind_cue,
    with_world,
};
use godot::classes::{ClassDb, INode, Node, PackedScene};
use godot::global::Error;
use godot::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// Each cue and the class of the child that stands for its hooks.
const CASES: [(&str, Option<&str>); 3] = [
    ("Cue.Bare", None),
    ("Cue.Asked", Some("CueAsks")),
    ("Cue.Hooked", Some("CueMarks")),
];
const LOOP_GROUP: &str = "loop";
/// Long enough for the timers of a cue to run out.
const PAUSE: f64 = 0.15;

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
    for (tag, _) in CASES {
        tags.add(tag).ok()?;
    }
    World::new(WorldConfig {
        limits: Limits::default(),
        table: TagTable::build(&tags).ok()?,
        random: Box::new(GodotRandom),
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

fn cue_scene(hooks: Option<&str>) -> Option<Gd<PackedScene>> {
    let mut lasting = Node::new_alloc();
    lasting.add_to_group_ex(LOOP_GROUP).persistent(true).done();
    let lasting = packed(lasting)?;
    let mut looping = set("looping");
    let particles: Array<Gd<PackedScene>> = [lasting].into_iter().collect();
    looping.set("particles", &particles.to_variant());
    let mut notify = CueNotify::new_alloc();
    {
        let mut held = notify.bind_mut();
        held.destroy_delay = 0.05;
        held.recurring_interval = 0.02;
        held.burst = Some(set("burst"));
        held.on_application = Some(set("applied"));
        held.looping = Some(looping);
        held.recurring = Some(set("again"));
        held.on_removal = Some(set("removal"));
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

#[derive(Default)]
enum Step {
    #[default]
    Begin,
    Playing(EntityId, CueHandle),
    Removed,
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
        let Some((tag, hooks)) = CASES.get(self.case).copied() else {
            say("CUE_HOST_DONE");
            self.stop();
            return;
        };
        self.waited += delta;
        match self.step {
            Step::Begin => match self.begin(tag, hooks) {
                Some((entity, handle)) => {
                    self.step = Step::Playing(entity, handle);
                    self.waited = 0.0;
                }
                None => {
                    say("FAIL the_cue_did_not_begin");
                    self.stop();
                }
            },
            Step::Playing(entity, handle) if self.waited >= PAUSE => {
                let recurred = self.again.replace(0) > 0;
                let held = self.held_loops();
                say(&["RECURRED ", bit(recurred), " HELD ", &held.to_string()].concat());
                let removed = with_world(|world| world.remove_cue(entity, handle));
                if removed != Ok(true) {
                    say("FAIL the_cue_was_not_removed");
                }
                self.again.set(0);
                self.step = Step::Removed;
                self.waited = 0.0;
            }
            // What the removal left, once its timers have run out.
            Step::Removed if self.waited >= PAUSE => {
                let (held, again) = (self.held_loops(), self.again.replace(0));
                say(&["LEFT ", &held.to_string(), " ", &again.to_string()].concat());
                unbind_cue(tag);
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
