//! An ability that is a node of a scene: its class implements [`Ability`]
//! under `#[godot_dyn]`, and each instance of the ability is one of that scene,
//! under the component's `Abilities` node while the ability has it.

use crate::component::put_off;
use crate::component_of;
use crate::report::report;
use gas_core::signals::{Actor, EventData};
use gas_core::world::{Ability, AbilityCx, AbilityFactory, Flow, Wake, World};
use godot::classes::notify::NodeNotification;
use godot::classes::{INode, Node, PackedScene};
use godot::obj::DynGd;
use godot::prelude::*;
use std::rc::Rc;

/// The node of a component that its scene abilities stand under. The component
/// is lent out while one of its functions runs, so a child added to it then
/// cannot be told to it; a child of a child can be added at any time.
pub(crate) const HOLDER: &str = "Abilities";

/// The [`HOLDER`] node. With the component's own notification it puts off the
/// deletion of a component that is emitting a signal, so a listener may free it,
/// or free its body, as Unreal lets a delegate call `DestroyComponent` or
/// `Destroy`: the component is taken from its parent at once and the object
/// goes later. Its entity leaves the world at once too, unless a call of the
/// component holds it: then only this node is told, and the entity leaves with
/// the object.
#[derive(GodotClass)]
#[class(init, base=Node, internal)]
pub(crate) struct GasAbilities {
    base: Base<Node>,
}

#[godot_api]
impl INode for GasAbilities {
    fn on_notification(&mut self, what: NodeNotification) {
        if what != NodeNotification::PREDELETE {
            return;
        }
        // The engine frees this child from inside the component's deletion,
        // after taking the component from its parent, and reaches it even while
        // a call holds the component. The component is only asked as a node.
        let component = self.base().get_parent();
        if let Some(component) = component.filter(|node| node.get_parent().is_none()) {
            put_off(component);
        }
    }
}

struct SceneAbility {
    node: DynGd<Node, dyn Ability>,
}

impl SceneAbility {
    /// Run `call` on the node, unless the game freed it.
    fn ask<R>(&self, gone: R, call: impl FnOnce(&dyn Ability) -> R) -> R {
        if !self.node.is_instance_valid() {
            return gone;
        }
        call(&*self.node.dyn_bind())
    }

    /// Stand the node with the abilities of the owner, once it has a component.
    fn seat(&self, cx: &AbilityCx<'_>) {
        if !self.node.is_instance_valid() || self.node.get_parent().is_some() {
            return;
        }
        let component = component_of(cx.entity());
        let holder = component.and_then(|component| component.get_node_or_null(HOLDER));
        if let Some(mut holder) = holder {
            holder.add_child(&self.node.clone().into_gd());
        }
    }
}

impl Drop for SceneAbility {
    fn drop(&mut self) {
        if self.node.is_instance_valid() {
            self.node.queue_free();
        }
    }
}

impl Ability for SceneAbility {
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow {
        self.seat(cx);
        self.ask(Flow::Returned, |node| node.activate(cx))
    }

    fn resume(&self, cx: &mut AbilityCx<'_>, wake: Wake) -> Flow {
        self.ask(Flow::Returned, |node| node.resume(cx, wake))
    }

    fn input_pressed(&self, cx: &mut AbilityCx<'_>) {
        self.ask((), |node| node.input_pressed(cx));
    }

    fn active_input_pressed(&self, cx: &mut AbilityCx<'_>) {
        self.ask((), |node| node.active_input_pressed(cx));
    }

    fn input_released(&self, cx: &mut AbilityCx<'_>) {
        self.ask((), |node| node.input_released(cx));
    }

    fn active_input_released(&self, cx: &mut AbilityCx<'_>) {
        self.ask((), |node| node.active_input_released(cx));
    }

    fn ended(&self, cx: &mut AbilityCx<'_>, cancelled: bool) {
        self.ask((), |node| node.ended(cx, cancelled));
    }

    fn granted(&self, cx: &mut AbilityCx<'_>) {
        self.seat(cx);
        self.ask((), |node| node.granted(cx));
    }

    fn removed(&self, cx: &mut AbilityCx<'_>) {
        self.ask((), |node| node.removed(cx));
    }

    fn avatar_changed(&self, cx: &mut AbilityCx<'_>, old: Option<Actor>, new: Option<Actor>) {
        self.ask((), |node| node.avatar_changed(cx, old, new));
    }

    fn should_respond_to_event(&self, event: &EventData) -> bool {
        self.ask(false, |node| node.should_respond_to_event(event))
    }

    fn can_be_cancelled(&self) -> bool {
        self.ask(true, |node| node.can_be_cancelled())
    }

    fn renew(&mut self) {
        if self.node.is_instance_valid() {
            self.node.dyn_bind_mut().renew();
        }
    }

    fn save_run(&self, world: &World) -> Option<Vec<u8>> {
        self.ask(None, |node| node.save_run(world))
    }

    fn load_run(&self, state: &[u8]) -> bool {
        self.ask(false, |node| node.load_run(state))
    }

    fn restored(&self, cx: &mut AbilityCx<'_>) {
        self.seat(cx);
        self.ask((), |node| node.restored(cx));
    }
}

fn instantiate(path: &str) -> Option<DynGd<Node, dyn Ability>> {
    let scene = try_load::<PackedScene>(path).ok()?;
    let node = scene.try_instantiate_as::<Node>()?;
    match node.try_dynify::<dyn Ability>() {
        Ok(ability) => Some(ability),
        Err(mut node) => {
            node.queue_free();
            None
        }
    }
}

/// The factory of an ability definition whose instances are the scene at
/// `path`.
pub fn scene_ability(path: &str) -> AbilityFactory {
    let path: Rc<str> = path.into();
    Rc::new(move || match instantiate(&path) {
        Some(node) => Some(Box::new(SceneAbility { node }) as Box<dyn Ability>),
        None => {
            report(&["GAS_Core: no ability can be made of the scene ", &path]);
            None
        }
    })
}
