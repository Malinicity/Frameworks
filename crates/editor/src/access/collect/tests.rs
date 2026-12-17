use super::{Behavior, Collect, ROOT, Snapshot};
use crate::access::{Info, Mark};
use crate::studio::Message;
use accesskit::{Node, NodeId, Role, Toggled};
use iced::advanced::widget::Operation;
use iced::advanced::widget::operation::{Focusable, Outcome, Scrollable, TextInput, scrollable};
use iced::{Point, Rectangle, Size, Vector};

fn at(x: f32, y: f32) -> Rectangle {
    Rectangle::new(Point::new(x, y), Size::new(40.0, 20.0))
}

fn open(walk: &mut Collect, info: Info) {
    walk.custom(None, at(0.0, 0.0), &mut Mark::open(info));
}

fn close(walk: &mut Collect) {
    walk.custom(None, at(0.0, 0.0), &mut Mark::Close);
}

fn button(walk: &mut Collect, label: &str, press: Option<Message>) {
    open(walk, Info::new(Role::Button).pressing(press));
    walk.text(None, at(0.0, 0.0), label);
    close(walk);
}

fn snapshot(walk: &Collect) -> Snapshot {
    match walk.finish() {
        Outcome::Some(snapshot) => snapshot,
        _ => Snapshot::default(),
    }
}

fn find<'a>(tree: &'a Snapshot, role: Role, name: &str) -> Option<&'a (NodeId, Node)> {
    tree.nodes.iter().find(|(_, node)| {
        node.role() == role && (node.label() == Some(name) || node.value() == Some(name))
    })
}

fn press(tree: &Snapshot, id: NodeId) -> Option<&Message> {
    tree.behaviors
        .iter()
        .find_map(|(at, behavior)| match behavior {
            Behavior::Press(message) if *at == id => Some(message.as_ref()),
            _ => None,
        })
}

#[test]
fn a_button_is_named_by_its_text_and_presses_its_message() {
    let mut walk = Collect::default();
    button(&mut walk, "Validate", Some(Message::Validate));
    let tree = snapshot(&walk);
    let found = find(&tree, Role::Button, "Validate");
    assert!(found.is_some());
    assert!(matches!(
        found.and_then(|(id, _)| press(&tree, *id)),
        Some(Message::Validate)
    ));
    assert!(find(&tree, Role::Label, "Validate").is_none());
}

#[test]
fn a_declared_name_names_a_button_that_only_draws_an_icon() {
    let mut walk = Collect::default();
    open(
        &mut walk,
        Info::new(Role::Button)
            .named("Undo")
            .pressing(Some(Message::Undo)),
    );
    close(&mut walk);
    assert!(find(&snapshot(&walk), Role::Button, "Undo").is_some());
}

#[test]
fn a_button_without_a_message_is_disabled() {
    let mut walk = Collect::default();
    button(&mut walk, "Run", None);
    let tree = snapshot(&walk);
    let found = find(&tree, Role::Button, "Run");
    assert!(found.is_some_and(|(id, node)| node.is_disabled() && press(&tree, *id).is_none()));
}

#[test]
fn a_checkbox_reports_whether_it_is_checked() {
    let mut walk = Collect::default();
    let mut info = Info::new(Role::CheckBox)
        .named("Enabled")
        .pressing(Some(Message::SetEnabled(false)));
    info.checked = Some(true);
    open(&mut walk, info);
    close(&mut walk);
    let tree = snapshot(&walk);
    let found = find(&tree, Role::CheckBox, "Enabled");
    assert!(found.is_some_and(|(_, node)| node.toggled() == Some(Toggled::True)));
}

#[test]
fn a_choice_offers_one_button_per_value() {
    let mut walk = Collect::default();
    let mut info = Info::new(Role::Group).named("Target, Character");
    info.options = vec![
        (String::from("Character"), Message::Snap),
        (String::from("Entity"), Message::Minimap),
    ];
    open(&mut walk, info);
    close(&mut walk);
    let tree = snapshot(&walk);
    let entity = find(&tree, Role::Button, "Entity");
    assert!(matches!(
        entity.and_then(|(id, _)| press(&tree, *id)),
        Some(Message::Minimap)
    ));
    let group = find(&tree, Role::Group, "Target, Character");
    assert!(group.is_some_and(|(_, node)| node.children().len() == 2));
}

#[test]
fn a_dialog_leaves_nothing_behind_it_reachable() {
    let mut walk = Collect::default();
    button(&mut walk, "Validate", Some(Message::Validate));
    open(&mut walk, Info::new(Role::Dialog).named("Unsaved changes"));
    button(&mut walk, "Discard", Some(Message::Snap));
    close(&mut walk);
    let tree = snapshot(&walk);
    assert!(find(&tree, Role::Dialog, "Unsaved changes").is_some_and(|(_, node)| node.is_modal()));
    assert!(find(&tree, Role::Button, "Discard").is_some());
    assert!(find(&tree, Role::Button, "Validate").is_none());
    assert_eq!(tree.behaviors.len(), 1);
}

#[test]
fn loose_text_is_read_and_decoration_is_not() {
    let mut walk = Collect::default();
    walk.text(None, at(0.0, 0.0), "Target: Godot 4.8");
    walk.text(None, at(0.0, 0.0), "│");
    let tree = snapshot(&walk);
    assert!(find(&tree, Role::Label, "Target: Godot 4.8").is_some());
    assert!(find(&tree, Role::Label, "│").is_none());
}

struct Still;

impl Scrollable for Still {
    fn snap_to(&mut self, _: scrollable::RelativeOffset<Option<f32>>) {}
    fn scroll_to(&mut self, _: scrollable::AbsoluteOffset<Option<f32>>) {}
    fn scroll_by(&mut self, _: scrollable::AbsoluteOffset, _: Rectangle, _: Rectangle) {}
}

#[test]
fn scrolled_content_is_placed_where_it_is_drawn() {
    let mut walk = Collect::default();
    let bounds = at(0.0, 0.0);
    walk.scrollable(None, bounds, bounds, Vector::new(0.0, 100.0), &mut Still);
    walk.traverse(&mut |inside| inside.text(None, at(10.0, 130.0), "Row"));
    walk.text(None, at(10.0, 130.0), "After");
    let tree = snapshot(&walk);
    let top = |name| {
        find(&tree, Role::Label, name).and_then(|(_, node)| node.bounds().map(|rect| rect.y0))
    };
    assert_eq!(top("Row"), Some(30.0));
    assert_eq!(top("After"), Some(130.0));
}

#[test]
fn a_control_keeps_its_identity_when_another_appears() {
    let mut walk = Collect::default();
    button(&mut walk, "Validate", Some(Message::Validate));
    let before = find(&snapshot(&walk), Role::Button, "Validate").map(|(id, _)| *id);
    let mut walk = Collect::default();
    button(&mut walk, "Run", None);
    button(&mut walk, "Validate", Some(Message::Validate));
    let after = find(&snapshot(&walk), Role::Button, "Validate").map(|(id, _)| *id);
    assert!(before.is_some());
    assert_eq!(before, after);
}

#[test]
fn equal_controls_have_distinct_identities() {
    let mut walk = Collect::default();
    button(&mut walk, "Delete…", Some(Message::Delete));
    button(&mut walk, "Delete…", Some(Message::Delete));
    let tree = snapshot(&walk);
    let mut ids: Vec<u64> = tree.nodes.iter().map(|(id, _)| id.0).collect();
    ids.sort_unstable();
    let count = ids.len();
    ids.dedup();
    assert_eq!(count, 3);
    assert_eq!(ids.len(), 3);
}

struct Input {
    focused: bool,
}

impl Focusable for Input {
    fn is_focused(&self) -> bool {
        self.focused
    }
    fn focus(&mut self) {
        self.focused = true;
    }
    fn unfocus(&mut self) {
        self.focused = false;
    }
}

impl TextInput for Input {
    fn text(&self) -> &str {
        "Set Health"
    }
    fn move_cursor_to_front(&mut self) {}
    fn move_cursor_to_end(&mut self) {}
    fn move_cursor_to(&mut self, _: usize) {}
    fn select_all(&mut self) {}
    fn select_range(&mut self, _: usize, _: usize) {}
}

#[test]
fn a_text_field_reports_its_name_its_text_and_the_focus() {
    let mut walk = Collect::default();
    open(&mut walk, Info::new(Role::TextInput).named("Node name"));
    let mut input = Input { focused: true };
    walk.text_input(None, at(0.0, 0.0), &mut input);
    walk.focusable(None, at(0.0, 0.0), &mut input);
    close(&mut walk);
    let tree = snapshot(&walk);
    let found = tree
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::TextInput);
    assert!(found.is_some_and(|(_, node)| {
        node.label() == Some("Node name") && node.value() == Some("Set Health")
    }));
    assert_eq!(tree.focused, found.map(|(id, _)| *id));
    assert!(tree.behaviors.iter().any(|(id, behavior)| {
        Some(*id) == tree.focused && matches!(behavior, Behavior::Field(0))
    }));
}

#[test]
fn every_published_node_is_reachable_from_the_root() {
    let mut walk = Collect::default();
    open(&mut walk, Info::new(Role::Group).named("Set Health"));
    button(&mut walk, "Exec", Some(Message::Snap));
    close(&mut walk);
    walk.text(None, at(0.0, 0.0), "Ready");
    let tree = snapshot(&walk);
    let mut reached = vec![ROOT];
    let mut next = 0;
    while let Some(id) = reached.get(next).copied() {
        next += 1;
        if let Some((_, node)) = tree.nodes.iter().find(|(at, _)| *at == id) {
            reached.extend(node.children().iter().copied());
        }
    }
    assert_eq!(reached.len(), tree.nodes.len());
    assert_eq!(tree.nodes.len(), 4);
}
