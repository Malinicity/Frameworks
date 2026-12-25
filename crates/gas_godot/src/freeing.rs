//! Releasing a node later than it is destroyed, as Unreal's collector does: a
//! freed node leaves its parent at once and its object goes at the end of the
//! frame, so no code is freed from under itself.
//!
//! Every node of a Rust class takes a hidden guard child as it enters the tree,
//! from the first node Frameworks guards on. Code of the game does nothing.

use godot::classes::class_db::ApiType;
use godot::classes::node::InternalMode;
use godot::classes::notify::NodeNotification;
use godot::classes::{ClassDb, Engine, INode, Node, SceneTree};
use godot::global::Error;
use godot::prelude::*;
use std::cell::Cell;

/// The name the guard of a node goes by, when nothing else names it.
const NAME: &str = "FreeGuard";

thread_local! {
    /// How many signals of a component are being emitted outside the world's work.
    static TELLING: Cell<u32> = const { Cell::new(0) };
    /// Whether the nodes that enter the tree are being guarded.
    static WATCHING: Cell<bool> = const { Cell::new(false) };
}

/// Runs `emit`, which emits a signal of a component outside the world's work.
pub(crate) fn telling(emit: impl FnOnce()) {
    let _told = Telling::open();
    emit();
}

/// One signal being emitted; the count comes down however the emission ends.
struct Telling;

impl Telling {
    fn open() -> Self {
        TELLING.set(TELLING.get().saturating_add(1));
        Self
    }
}

impl Drop for Telling {
    fn drop(&mut self) {
        TELLING.set(TELLING.get().saturating_sub(1));
    }
}

/// Gives `node` its guard, and from then on every node of a Rust class.
pub fn guard(node: &mut Gd<Node>) {
    watch();
    keep(node);
}

fn keep(node: &mut Gd<Node>) {
    if !node.has_node(NAME) {
        let mut child = GasFreeGuard::new_alloc();
        child.set_name(NAME);
        node.add_child_ex(&child)
            .internal(InternalMode::BACK)
            .done();
    }
}

/// Once: guard each node of a Rust class as it enters the tree, and those in it.
pub(crate) fn watch() {
    if WATCHING.get() {
        return;
    }
    let main = Engine::singleton().get_main_loop();
    let Some(mut tree) = main.and_then(|main| main.try_cast::<SceneTree>().ok()) else {
        return;
    };
    let entering = Callable::from_fn("guard_entering", |said| {
        let node = said.first().and_then(|node| node.try_to::<Gd<Node>>().ok());
        if let Some(node) = node {
            keep_if_rust(node);
        }
    });
    WATCHING.set(tree.connect("node_added", &entering) == Error::OK);
    let root = tree.get_root();
    // Those already in: once whoever is setting up the tree is done with it.
    Callable::from_fn("guard_earlier", move |_| walk(root.clone().upcast())).call_deferred(&[]);
}

fn walk(node: Gd<Node>) {
    for child in node
        .get_children_ex()
        .include_internal(true)
        .done()
        .iter_shared()
    {
        walk(child);
    }
    keep_if_rust(node);
}

/// Only a node of a class of an extension can have code of the game in use.
fn keep_if_rust(mut node: Gd<Node>) {
    let class = StringName::from(&node.get_class());
    let rust = ClassDb::singleton().class_get_api_type(&class) == ApiType::EXTENSION;
    if rust && node.clone().try_cast::<GasFreeGuard>().is_err() {
        keep(&mut node);
    }
}

/// Called while the engine is deleting `node`: keeps its object until the end
/// of the frame. The engine still takes it from its parent and frees its children.
pub(crate) fn put_off(mut node: Gd<Node>) {
    // One that was asked to go later goes now, unless code of the game runs.
    let in_a_call = TELLING.get() > 0 || crate::host::at_work();
    // At the end of the game no tree is left, and there is no later.
    if (node.is_queued_for_deletion() && !in_a_call)
        || Engine::singleton().get_main_loop().is_none()
    {
        return;
    }
    node.cancel_free();
    node.queue_free();
}

#[cfg(test)]
mod tests {
    use super::{TELLING, telling};

    #[test]
    fn an_emission_that_unwinds_is_not_left_counted() {
        let told = std::panic::catch_unwind(|| telling(|| std::panic::panic_any(())));
        assert!(told.is_err());
        assert_eq!(TELLING.get(), 0);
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
        let parent = self.base().get_parent();
        if let Some(parent) = parent.filter(|node| node.get_parent().is_none()) {
            put_off(parent);
        }
    }
}
