use super::preview::lacking;
use super::properties::preset_of;
use super::{outline_name, parents};
use crate::studio::designer::{Shown, Typeface};
use builder::{Along, Paint, PaintText, PreviewControl, Screen, ViewRect, ViewSize};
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
fn a_font_the_editor_cannot_load_is_listed_with_the_controls_that_use_it() {
    let rect = ViewRect {
        x: 0.0,
        y: 0.0,
        width: 10.0,
        height: 10.0,
    };
    let said = |font| PaintText {
        outline: None,
        shadow: None,
        text: "Play".into(),
        color: [1.0; 4],
        size: 16.0,
        area: rect,
        horizontal: Along::Start,
        vertical: Along::Start,
        wrap: false,
        font,
    };
    let control = |path: &str, font| PreviewControl {
        path: path.into(),
        class: "Label".into(),
        rect,
        visible: true,
        text: "Play".into(),
        paint: Paint {
            label: Some(said(font)),
            ..Paint::default()
        },
    };
    let face = |name: &str, font| Typeface {
        name: name.into(),
        font,
    };
    let shown = Shown {
        screen: Screen::plain(ViewSize {
            width: 800,
            height: 600,
        }),
        controls: vec![
            control(".", Some(0)),
            control("Loaded", Some(1)),
            control("Plain", None),
        ],
        fonts: vec![
            face("Pixel", None),
            face("Serif", Some(iced::Font::MONOSPACE)),
        ],
        withheld: Vec::new(),
        pixels: None,
    };
    assert_eq!(
        lacking(&shown),
        ["Root: font Pixel · the editor cannot load its file"]
    );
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
