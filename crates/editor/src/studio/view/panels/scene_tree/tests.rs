use super::words::{described, node_label};
use crate::studio::resource_tools::compose::{Origin, Tree};
use builder::{Held, PropertyValue, SceneEdit, SceneNode};

#[test]
fn an_instance_says_of_what_scene_in_the_outline() {
    let node = |path: &str, origin: Origin| SceneNode {
        path: path.into(),
        held: Some(Held {
            class: "Node2D".into(),
            script: None,
        }),
        origin,
    };
    let instance = |scene: &str| Origin::Instance(scene.into());
    let tree = Tree::new(&[
        node(".", instance("res://base.tscn")),
        node("Held", instance("res://part.tscn")),
        node("Own", Origin::Here),
    ]);
    let labels = tree.rows().into_iter();
    let labels: Vec<String> = labels
        .filter_map(|(at, _)| tree.node(at))
        .map(node_label)
        .collect();
    assert_eq!(
        labels,
        [
            "Scene root  · Node2D  · inherits res://base.tscn",
            "Held  · Node2D  · instance of res://part.tscn",
            "Own  · Node2D",
        ]
    );
}

#[test]
fn a_staged_edit_reads_as_what_it_does() {
    let turned = SceneEdit::Transform2D {
        node: ".".into(),
        position: Some([1.0, -2.5]),
        rotation: Some(90_f64.to_radians()),
        scale: None,
        skew: None,
    };
    assert_eq!(
        described(&turned),
        "Set on the scene root: position 1, -2.5 · rotation 90°"
    );
    let moved = SceneEdit::Reorder {
        node: "A".into(),
        index: 0,
    };
    assert_eq!(described(&moved), "Move A to place 1");
    let given = SceneEdit::Set {
        node: "A".into(),
        property: "modulate".into(),
        value: PropertyValue::Numbers(vec![1.0, 0.5, 0.0, 1.0]),
    };
    assert_eq!(described(&given), "Set modulate of A to 1, 0.5, 0, 1");
    let back = SceneEdit::Reset {
        node: ".".into(),
        property: "position".into(),
    };
    assert_eq!(described(&back), "Reset position of the scene root");
}
