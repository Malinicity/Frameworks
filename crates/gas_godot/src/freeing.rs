//! Putting off a deletion that comes while code of the game runs, as Unreal
//! never releases an object in the middle of a call: the node leaves its parent
//! at once and its object goes at the end of the frame.
//!
//! Code of the game runs while the world is at work, which covers abilities,
//! cues and whoever listens to them, and inside [`telling`]. A node takes part
//! with [`guard`].

use godot::classes::node::InternalMode;
use godot::classes::notify::NodeNotification;
use godot::classes::{INode, Node};
use godot::prelude::*;
use std::cell::Cell;

/// The name the guard of a node goes by, when nothing else names it.
const NAME: &str = "FreeGuard";

thread_local! {
    /// How many calls made with `telling` are running, one inside another.
    static TELLING: Cell<u32> = const { Cell::new(0) };
}

/// Runs `call`, which tells code of the game something outside the world's
/// work: emits a signal or calls a method of the game. Until it returns, no
/// node with a guard loses its object, whichever node is telling: one at work
/// under the emitter is as much in use as the emitter.
pub fn telling(call: impl FnOnce()) {
    TELLING.set(TELLING.get().saturating_add(1));
    call();
    TELLING.set(TELLING.get().saturating_sub(1));
}

/// Gives `node` a hidden child that puts off its deletion while code runs.
pub fn guard(node: &mut Gd<Node>) {
    if !node.has_node(NAME) {
        let mut child = GasFreeGuard::new_alloc();
        child.set_name(NAME);
        node.add_child_ex(&child)
            .internal(InternalMode::BACK)
            .done();
    }
}

/// Whether code of the game may be on the stack.
fn in_a_call() -> bool {
    TELLING.get() > 0 || crate::host::at_work()
}

/// Called while the engine is deleting `node`: if code of the game is running,
/// the object is kept until the end of the frame. The engine still takes it from
/// its parent and frees its children.
pub(crate) fn put_off(mut node: Gd<Node>) {
    if in_a_call() {
        node.cancel_free();
        node.queue_free();
    }
}

/// Called while the engine is deleting `node`: if code of the game is running,
/// what stands under it is taken out before the engine frees it, and goes at the
/// end of the frame. For the nodes Frameworks runs that code on.
pub(crate) fn take_out(node: &mut Gd<Node>) {
    if !in_a_call() {
        return;
    }
    let children = node.get_children_ex().include_internal(true).done();
    for mut child in children.iter_shared() {
        node.remove_child(&child);
        child.queue_free();
    }
}

/// The child that catches the deletion of its parent. The engine frees it from
/// inside that deletion, after taking the parent from its own parent, and
/// reaches it even while a call holds the parent. The parent is only asked as a
/// node. It is also the holder of the scene abilities of a component.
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
        // The abilities it holds may be running: they are not lost with it.
        take_out(&mut self.base_mut());
        let parent = self.base().get_parent();
        if let Some(parent) = parent.filter(|node| node.get_parent().is_none()) {
            put_off(parent);
        }
    }
}
