//! An ability and the hook of a cue are code of the game as a listener is: the
//! body they run on may be freed by them too.

use crate::dash::ProbeDash;
use crate::{GasProbe, check, detached};
use gas_core::world::GrantOptions;
use gas_godot::{CueArgs, CueEffectSet, CueNotify, HOOKS_NODE, library, with_world};
use godot::classes::{Node, PackedScene};
use godot::global::Error;
use godot::prelude::*;

/// Its `executed` frees the body its cue plays on.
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
}

/// Marked to go, with its memory still there.
fn kept(node: &Gd<Node>) -> bool {
    node.is_instance_valid() && node.is_queued_for_deletion()
}

impl GasProbe {
    pub(crate) fn at_work(&mut self) -> bool {
        self.ability_at_work() & self.hook_at_work() & self.cue_alone()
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
