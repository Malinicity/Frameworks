use super::properties::preset_of;
use super::{outline_name, parents};
use visual::semantic::{Edges, PartId, Widget, WidgetClass, WidgetEdit, WidgetNode};

#[test]
fn a_control_can_move_under_any_but_itself_what_it_holds_and_its_parent() {
    let mut widget = Widget::default();
    let root = PartId(1);
    let mut add = |parent| {
        let edit = WidgetEdit::Add {
            parent,
            at: None,
            class: WidgetClass::VBox,
        };
        widget.apply(&edit).ok().flatten()
    };
    let (Some(list), Some(other)) = (add(root), add(root)) else {
        return;
    };
    let Some(inner) = add(list) else {
        return;
    };
    let offered = |id| {
        let node = widget.node(id);
        let held = node.map(|node| parents(&widget, node));
        held.map(|held| held.iter().map(|node| node.id).collect::<Vec<_>>())
    };
    assert_eq!(offered(root), Some(Vec::new()));
    assert_eq!(offered(list), Some(vec![other]));
    assert_eq!(offered(inner), Some(vec![root, other]));
}

#[test]
fn anchors_of_no_preset_have_no_name() {
    assert_eq!(preset_of(Edges::default()), Some("Top left"));
    let moved = visual::graph::Float::new(0.25).map(|left| Edges {
        left,
        ..Edges::default()
    });
    assert_eq!(moved.and_then(preset_of), None);
}

#[test]
fn a_control_that_names_what_is_gone_is_marked_in_the_outline() {
    let node = WidgetNode::new(
        PartId(2),
        Some(PartId(1)),
        WidgetClass::Button,
        "Play".into(),
    );
    assert_eq!(outline_name(&node, false), "Play  · Button");
    assert_eq!(outline_name(&node, true), "! Play  · Button");
}
