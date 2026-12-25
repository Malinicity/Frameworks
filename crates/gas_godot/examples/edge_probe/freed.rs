//! Tasks, aims and animations whose nodes are gone, or never were.

use crate::{EdgeProbe, bare, run_task};
use gas_core::signals::{Place, TargetData, TargetHit};
use gas_core::targeting::Confirmation;
use gas_godot::{
    AbilitySystemComponent, Aim, Aimer, AnimationShape, PlayAnimation, SpawnActor, Surface,
    VisualizeTargeting, WaitOverlap, with_world,
};
use godot::classes::{AnimationMixer, AnimationPlayer, Area3D, INode, Node, PackedScene};
use godot::global::Error;
use godot::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

thread_local! {
    /// How many sparks are in memory.
    static LIVE: Cell<i32> = const { Cell::new(0) };
}

/// A node that counts itself, to see one that nobody holds.
#[derive(GodotClass)]
#[class(base=Node)]
struct ProbeSpark {
    base: Base<Node>,
}

#[godot_api]
impl INode for ProbeSpark {
    fn init(base: Base<Node>) -> Self {
        LIVE.set(LIVE.get() + 1);
        Self { base }
    }
}

impl Drop for ProbeSpark {
    fn drop(&mut self) {
        LIVE.set(LIVE.get() - 1);
    }
}

/// A scene whose root is `root`, which is freed.
fn packed(root: Gd<Node>) -> Option<Gd<PackedScene>> {
    let mut scene = PackedScene::new_gd();
    let held = scene.pack(&root) == Error::OK;
    root.free();
    held.then_some(scene)
}

/// A node that was, and is not. A node of the engine's own class goes at once;
/// one of a Rust class in the tree is put off to the end of the frame.
fn freed() -> Gd<Node> {
    let node = Node::new_alloc();
    let gone = node.clone();
    node.free();
    gone
}

fn place(position: Vector3) -> Aim {
    Aim::Placement {
        position,
        normal: Vector3::UP,
        max_range: 0.0,
    }
}

fn aimer(probe: &mut EdgeProbe) -> Option<Rc<RefCell<Aimer>>> {
    let (source, _) = probe.component()?;
    let made = Aimer::new(source, Confirmation::UserConfirmed, place(Vector3::ZERO));
    Some(Rc::new(RefCell::new(made)))
}

/// Run a spawn that has nowhere to go: nothing may be made.
fn spawns_nothing(into: Option<Gd<Node>>) -> bool {
    let (Some(scene), Some(entity)) = (packed(ProbeSpark::new_alloc().upcast()), bare()) else {
        return false;
    };
    let before = LIVE.get();
    run_task(entity, Rc::new(SpawnActor::new(scene, into))) && LIVE.get() == before
}

impl EdgeProbe {
    pub(crate) fn spawn_alone(&mut self) -> bool {
        spawns_nothing(None)
    }

    pub(crate) fn spawn_freed(&mut self) -> bool {
        spawns_nothing(Some(freed()))
    }

    fn visualizes_nothing(&mut self, into: Option<Gd<Node>>) -> bool {
        let scene = packed(ProbeSpark::new_alloc().upcast());
        let (Some(scene), Some(aimer), Some(entity)) = (scene, aimer(self), bare()) else {
            return false;
        };
        let task = VisualizeTargeting::new(aimer, scene, into);
        let before = LIVE.get();
        run_task(entity, Rc::new(task)) && LIVE.get() == before
    }

    pub(crate) fn reticle_alone(&mut self) -> bool {
        self.visualizes_nothing(None)
    }

    pub(crate) fn reticle_freed(&mut self) -> bool {
        self.visualizes_nothing(Some(freed()))
    }

    pub(crate) fn reticle_gone(&mut self) -> bool {
        let scene = packed(Node::new_alloc());
        let (Some(scene), Some(aimer), Some(entity)) = (scene, aimer(self), bare()) else {
            return false;
        };
        let parent = Node::new_alloc();
        self.base_mut().add_child(&parent);
        let task = VisualizeTargeting::new(Rc::clone(&aimer), scene, Some(parent.clone()));
        if !run_task(entity, Rc::new(task)) {
            return false;
        }
        let Some(reticle) = parent.get_child(0) else {
            return false;
        };
        reticle.free();
        {
            let mut aimer = aimer.borrow_mut();
            aimer.aim = place(Vector3::RIGHT);
            aimer.begin();
            aimer.update_preview();
        }
        let advanced = with_world(|world| world.advance(entity, 0.1, None));
        parent.free();
        advanced == Ok(true)
    }

    pub(crate) fn given_back(&mut self) -> bool {
        let scene = packed(Node::new_alloc());
        let (Some(scene), Some(spawner), Some(waiter)) = (scene, bare(), bare()) else {
            return false;
        };
        let parent = Node::new_alloc();
        self.base_mut().add_child(&parent);
        let spawn = Rc::new(SpawnActor::new(scene, Some(parent.clone())));
        let mut area = Area3D::new_alloc();
        self.base_mut().add_child(&area);
        let Some(wait) = WaitOverlap::new(area.clone().upcast(), None) else {
            return false;
        };
        let wait = Rc::new(wait);
        let ran = run_task(spawner, spawn.clone()) && run_task(waiter, wait.clone());
        let body = Node::new_alloc();
        area.emit_signal("body_entered", &[body.to_variant()]);
        let held = ran && spawn.spawned().is_some() && wait.entered().is_some();
        body.free();
        parent.free();
        let gone = spawn.spawned().is_none() && wait.entered().is_none();
        area.free();
        held && gone
    }

    pub(crate) fn aim_freed(&mut self) -> bool {
        let Some(checking) = bare() else {
            return false;
        };
        let source = AbilitySystemComponent::new_alloc();
        let mut aimer = Aimer::new(
            source.clone(),
            Confirmation::UserConfirmed,
            place(Vector3::ZERO),
        );
        // The first `free` of a component puts it off; the second is at once,
        // as the end of the frame would be.
        let gone = source.clone();
        source.clone().free();
        source.free();
        if gone.is_instance_valid() {
            return false;
        }
        aimer.begin();
        let empty = aimer.update_preview() == TargetData::new();
        let mut sent = TargetData::new();
        sent.push(TargetHit::place(Place::Space {
            position: [0.0; 3],
            normal: [0.0, 1.0, 0.0],
        }));
        empty && !aimer.validate(&sent, checking)
    }

    pub(crate) fn mixer_freed(&mut self) -> bool {
        let Some(entity) = bare() else {
            return false;
        };
        let mixer: Gd<AnimationMixer> = AnimationPlayer::new_alloc().upcast();
        let task = PlayAnimation::new(mixer.clone(), "walk".into(), AnimationShape::default());
        let walk = StringName::from("walk");
        let surface = Surface::of(&mixer);
        mixer.clone().free();
        let silent = surface.is_some_and(|mut surface| {
            surface.shape(2.0, 1.0);
            !surface.can_play(&walk)
                && surface.length_of(&walk) == 0.0
                && surface.marker_time(&walk, &walk).is_none()
        });
        silent && Surface::of(&mixer).is_none() && run_task(entity, Rc::new(task))
    }
}
