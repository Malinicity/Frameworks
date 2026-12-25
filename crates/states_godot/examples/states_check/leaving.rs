//! A listener may free the body of a node that is telling or at work, as Unreal
//! lets a delegate call `Destroy`: the node leaves the tree at once and its
//! object goes by a later frame.

use crate::check;
use crate::drive::frame;
use godot::classes::Node;
use godot::prelude::*;

/// Each body, the node of it that runs, and the node whose signal frees it.
const CASES: [(&str, &str, &str, &str); 5] = [
    (
        "a_bag_outlasts_its_signal",
        "Packed",
        "Bag",
        "items_changed",
    ),
    (
        "a_journal_outlasts_its_signal",
        "Logged",
        "Journal",
        "quest_state_changed",
    ),
    (
        "a_dialogue_outlasts_its_signal",
        "Spoken",
        "Dialogue",
        "line_shown",
    ),
    (
        "a_tree_outlasts_its_signal",
        "Thinking",
        "Runner",
        "state_changed",
    ),
    // The bag tells while the dialogue that gives the item is at work.
    (
        "a_node_at_work_outlasts_another_s_signal",
        "Shared",
        "Dialogue",
        "items_changed",
    ),
];

fn text(value: &str) -> Variant {
    GString::from(value).to_variant()
}

/// The call that makes each node tell.
fn set_off(node: &mut Gd<Node>, name: &str) {
    match name {
        "Bag" => node.call("add_item", &[text("Key"), 1.to_variant()]),
        "Journal" => node.call("accept_quest", &[text("Later")]),
        "Dialogue" => node.call("start_dialogue", &[text("Agree")]),
        _ => node.call("start", &[]),
    };
}

pub(crate) async fn drive(root: &Gd<Node>) -> bool {
    let mut held = true;
    let mut kept = Vec::new();
    for (case, body, at_work, signal) in CASES {
        let body = root.get_node_as::<Node>(body);
        let mut node = body.get_node_as::<Node>(at_work);
        let teller = if signal == "items_changed" {
            "Bag"
        } else {
            at_work
        };
        let mut teller = body.get_node_as::<Node>(teller);
        let doomed = body.clone();
        let free = Callable::from_fn("free_body", move |_| {
            if doomed.is_instance_valid() {
                doomed.clone().free();
            }
        });
        teller.connect(signal, &free);
        set_off(&mut node, at_work);
        let left = !body.is_instance_valid()
            && node.is_instance_valid()
            && node.is_queued_for_deletion()
            && node.get_parent().is_none();
        held &= check(case, left);
        kept.push(node);
    }
    frame(root).await;
    let gone = kept.iter().all(|node| !node.is_instance_valid());
    held & check("what_listeners_freed_is_gone_by_a_later_frame", gone)
}
