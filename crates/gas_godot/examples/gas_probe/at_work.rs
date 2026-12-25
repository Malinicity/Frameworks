//! An ability, the hook of a cue and any node of the game are code of the game
//! as a listener is: the body they run on may be freed by them too.

use crate::dash::ProbeDash;
use crate::{GasProbe, check, detached, disposed, stun};
use gas_core::signals::CueParams;
use gas_core::world::GrantOptions;
use gas_godot::{
    CueArgs, CueEffectSet, CueNotify, HOOKS_NODE, TargetReticle3D, bind_cue, library, unbind_cue,
    with_world,
};
use godot::classes::{Node, PackedScene};
use godot::global::Error;
use godot::prelude::*;
use std::cell::Cell;

/// The cue of the probe that stays until it is taken away.
pub(crate) const CUE: &str = "GameplayCue.Probe";

thread_local! {
    /// How many times the cue that stays was told it is over.
    static FINISHED: Cell<u32> = const { Cell::new(0) };
}

/// Its hooks free the body their cue plays on.
#[derive(GodotClass)]
#[class(init, base=Node)]
struct ProbeHooks {
    base: Base<Node>,
}

#[godot_api]
impl ProbeHooks {
    #[func]
    fn executed(&mut self, _args: Gd<CueArgs>) {
        let cue = self.base().get_parent();
        if let Some(body) = cue.and_then(|cue| cue.get_parent()) {
            body.free();
        }
    }

    #[func]
    fn on_active(&mut self, args: Gd<CueArgs>) {
        if let Some(mut cue) = self.base().get_parent() {
            let finished = Callable::from_fn("finished", |_| {
                FINISHED.set(FINISHED.get() + 1);
            });
            cue.connect("cue_finished", &finished);
        }
        self.executed(args);
    }
}

/// A node of the game that frees the one above it, told to or on its own.
#[derive(GodotClass)]
#[class(init, base=Node)]
struct ProbeKeeper {
    base: Base<Node>,
}

#[godot_api]
impl ProbeKeeper {
    #[func]
    fn let_go(&mut self) {
        if let Some(body) = self.base().get_parent() {
            body.free();
        }
    }

    #[func]
    fn heard(&mut self, _tag: StringName) {
        self.let_go();
    }
}

/// Marked to go, with its memory still there.
fn kept(node: &Gd<Node>) -> bool {
    node.is_instance_valid() && node.is_queued_for_deletion()
}

impl GasProbe {
    pub(crate) fn at_work(&mut self) -> bool {
        self.reticle() & self.node_on_its_own() & self.node_listening() & {
            self.ability_at_work() & self.hook_at_work() & self.cue_that_stays() & self.cue_alone()
        }
    }

    /// The listener of a reticle frees what the reticle stands under.
    fn reticle(&mut self) -> bool {
        let mut body = Node::new_alloc();
        self.base_mut().add_child(&body);
        let reticle = TargetReticle3D::new_alloc();
        body.add_child(&reticle);
        let mut reticle = reticle.upcast::<Node>();
        let doomed = body.clone();
        let leave = Callable::from_fn("leave", move |_| doomed.clone().free());
        reticle.connect("redrawn", &leave);
        reticle.set("radius", &2.0_f32.to_variant());
        let held = !body.is_instance_valid() && kept(&reticle);
        self.gone.push(reticle);
        check("a_reticle_outlasts_its_listener", held)
    }

    /// No code of Frameworks runs: the node does it on its own.
    fn node_on_its_own(&mut self) -> bool {
        let mut body = Node::new_alloc();
        self.base_mut().add_child(&body);
        let keeper = ProbeKeeper::new_alloc();
        body.add_child(&keeper);
        let mut keeper = keeper.upcast::<Node>();
        keeper.call("let_go", &[]);
        let held = !body.is_instance_valid() && kept(&keeper);
        self.gone.push(keeper);
        check("a_node_of_the_game_may_free_its_body", held)
    }

    fn node_listening(&mut self) -> bool {
        let mut component = self.component("Kept/AbilitySystemComponent");
        let entity = component.bind().entity();
        let mut body = self.base().get_node_as::<Node>("Kept");
        let keeper = ProbeKeeper::new_alloc();
        body.add_child(&keeper);
        let keeper = keeper.upcast::<Node>();
        let heard = Callable::from_object_method(&keeper, "heard");
        component.connect("tag_added", &heard);
        stun(&component, true);
        let held = detached(&component) && disposed(entity) && kept(&keeper);
        self.freed.push((component, entity));
        self.gone.push(keeper);
        check("a_listener_of_the_game_may_free_its_body", held)
    }

    /// A cue that left with its target is not told when its effect goes.
    fn cue_that_stays(&mut self) -> bool {
        let mut cue = CueNotify::new_alloc();
        let mut hooks = ProbeHooks::new_alloc();
        hooks.set_name(HOOKS_NODE);
        cue.add_child(&hooks);
        hooks.set_owner(&cue);
        let mut scene = PackedScene::new_gd();
        let bound = scene.pack(&cue) == Error::OK && bind_cue(CUE, &scene);
        cue.free();
        let component = self.component("Marked/AbilitySystemComponent");
        let entity = component.bind().entity();
        let added = with_world(|world| {
            let tag = world.table().find(CUE)?;
            world.add_cue(entity?, CueParams::new(tag))
        });
        let held = bound
            && matches!(added, Ok(Some(_)))
            && detached(&component)
            && disposed(entity)
            && FINISHED.get() == 0;
        self.freed.push((component, entity));
        unbind_cue(CUE);
        check("a_cue_that_left_is_not_told_it_is_over", held)
    }

    /// A cue with no target keeps what it makes on itself, and hands it over
    /// when it is taken away. The engine test reads that nothing was refused.
    fn cue_alone(&mut self) -> bool {
        let mut made = PackedScene::new_gd();
        let spark = Node::new_alloc();
        let packed = made.pack(&spark) == Error::OK;
        spark.free();
        let mut set = CueEffectSet::new_gd();
        set.bind_mut().particles.push(&made);
        let mut cue = CueNotify::new_alloc();
        cue.set("on_removal", &set.to_variant());
        let mut body = Node::new_alloc();
        self.base_mut().add_child(&body);
        body.add_child(&cue);
        cue.call("on_removed", &[CueArgs::new_gd().to_variant()]);
        let held = packed && cue.get_child_count() == 0 && body.get_child_count() == 2;
        body.queue_free();
        check("a_cue_with_no_target_hands_over_what_it_made", held)
    }

    /// Asked through a function of the component, which is in use meanwhile too.
    fn ability_at_work(&mut self) -> bool {
        let mut component = self.component("Cast/AbilitySystemComponent");
        let entity = component.bind().entity();
        let definition = library().and_then(|library| library.find_ability("Dash").cloned());
        let granted = entity.zip(definition).and_then(|(entity, definition)| {
            let granted =
                with_world(|world| world.grant(entity, &definition, GrantOptions::default()));
            granted.ok()?.ok()
        });
        let node = component.try_get_node_as::<ProbeDash>("Abilities/Dash");
        let (Some(_), Some(node)) = (granted, node) else {
            return check("an_ability_may_free_its_body", false);
        };
        node.bind().free_body_next();
        let node = node.upcast::<Node>();
        component.call(
            "try_activate_ability",
            &[StringName::from("Dash").to_variant()],
        );
        // In use by its own function, its entity leaves with its object, later.
        let held = detached(&component) && kept(&node);
        self.freed.push((component, entity));
        self.gone.push(node);
        check("an_ability_may_free_its_body", held)
    }

    fn hook_at_work(&mut self) -> bool {
        let mut body = Node::new_alloc();
        self.base_mut().add_child(&body);
        let mut cue = CueNotify::new_alloc();
        let mut hooks = ProbeHooks::new_alloc();
        hooks.set_name(HOOKS_NODE);
        cue.add_child(&hooks);
        body.add_child(&cue);
        let (hooks, mut cue) = (hooks.upcast::<Node>(), cue.upcast::<Node>());
        cue.call("executed", &[CueArgs::new_gd().to_variant()]);
        let held = !body.is_instance_valid() && kept(&cue) && kept(&hooks);
        self.gone.extend([cue, hooks]);
        check("a_cue_hook_may_free_its_body", held)
    }
}
