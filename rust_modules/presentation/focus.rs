//! `FocusGuard`, a child of the player: when the window loses focus, every held
//! action is released and the player forgets its orders.

use godot::classes::notify::NodeNotification;
use godot::classes::{INode, Input, InputMap, Node};
use godot::prelude::*;

use crate::modules::combat::actor::CombatActor;
use crate::modules::combat::player::PlayerControl;

#[derive(GodotClass)]
#[class(init, base=Node)]
pub struct FocusGuard {
    base: Base<Node>,
}

#[godot_api]
impl INode for FocusGuard {
    fn on_notification(&mut self, what: NodeNotification) {
        if matches!(
            what,
            NodeNotification::APPLICATION_FOCUS_OUT | NodeNotification::WM_WINDOW_FOCUS_OUT
        ) {
            self.release();
        }
    }
}

impl FocusGuard {
    fn release(&mut self) {
        let mut input = Input::singleton();
        for action in InputMap::singleton().get_actions().iter_shared() {
            if input.is_action_pressed(&action) {
                input.action_release(&action);
            }
        }
        let Some(player) = self.base().get_parent() else {
            return;
        };
        if let Some(mut rig) = player.try_get_node_as::<PlayerControl>("Rig") {
            rig.bind_mut().require_release();
        }
        if let Some(mut actor) = player.try_get_node_as::<CombatActor>("Combat") {
            actor.bind_mut().move_toward(Vector3::ZERO);
        }
    }
}
