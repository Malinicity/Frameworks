//! Putting off a deletion that comes while listeners run, as Unreal lets a
//! delegate call `DestroyComponent` or `Destroy`: the node leaves its parent at
//! once and its object goes at the end of the frame.
//!
//! A node takes part with [`guard`], and every signal the adapters raise from
//! it is emitted inside [`telling`].

use godot::classes::node::InternalMode;
use godot::classes::notify::NodeNotification;
use godot::classes::{INode, Node};
use godot::prelude::*;
use std::cell::Cell;

/// The name the guard of a node goes by, when nothing else names it.
const NAME: &str = "FreeGuard";

thread_local! {
    /// How many signals are being emitted now, one inside another.
    static TELLING: Cell<u32> = const { Cell::new(0) };
}

/// Runs `emit`, which emits a signal. Until it returns, no node with a guard
/// loses its object, whichever node is telling: one at work under the emitter
/// is as much in use as the emitter.
pub fn telling(emit: impl FnOnce()) {
    TELLING.set(TELLING.get().saturating_add(1));
    emit();
    TELLING.set(TELLING.get().saturating_sub(1));
}

/// Gives `node` a hidden child that puts off its deletion while listeners run.
pub fn guard(node: &mut Gd<Node>) {
    if !node.has_node(NAME) {
        let mut child = GasFreeGuard::new_alloc();
        child.set_name(NAME);
        node.add_child_ex(&child)
            .internal(InternalMode::BACK)
            .done();
    }
}

/// Called while the engine is deleting `node`: if listeners are running, the
/// object is kept until the end of the frame. The engine still takes it from
/// its parent and frees its children.
pub(crate) fn put_off(mut node: Gd<Node>) {
    if TELLING.get() > 0 {
        node.cancel_free();
        node.queue_free();
    }
}

/// The child that catches the deletion of its parent. The engine frees it from
/// inside that deletion, after taking the parent from its own parent, and
/// reaches it even while a call holds the parent. The parent is only asked as a
/// node.
#[derive(GodotClass)]
#[class(init, base=Node, internal)]
pub(crate) struct GasFreeGuard {
    base: Base<Node>,
}

#[godot_api]
impl INode for GasFreeGuard {
    fn on_notification(&mut self, what: NodeNotification) {
        if what != NodeNotification::PREDELETE {
            return;
        }
        let parent = self.base().get_parent();
        if let Some(parent) = parent.filter(|node| node.get_parent().is_none()) {
            put_off(parent);
        }
    }
}
