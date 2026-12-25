//! What the screens keep while they are out of sight, and what the keyboard
//! reaches.

use crate::access::{check, reachable};
use crate::graph::GraphView;
use crate::studio::files::{Action, FileCommand};
use crate::studio::welcome::{Msg, SAMPLE};
use crate::studio::{Message, Studio};
use iced::advanced::widget::Tree;
use iced::advanced::widget::tree::{State, Tag};
use iced::widget::checkbox;
use iced::{Element, Renderer};
use visual::graph::GraphError;

/// Put in place of the state of a widget: it is there as long as that is.
struct Marker;

fn marked(tree: &Tree) -> bool {
    matches!(&tree.state, State::Some(held) if held.is::<Marker>())
}

fn find(tree: &mut Tree, tag: Tag) -> Option<&mut Tree> {
    if tree.tag == tag {
        return Some(tree);
    }
    tree.children.iter_mut().find_map(|child| find(child, tag))
}

fn canvas_tag(studio: &Studio) -> Tag {
    let zoom = std::cell::Cell::new(100);
    let canvas: Element<'_, Message> = GraphView {
        graph: studio.session().graph(),
        tab: studio.workspace.active,
        zoom: &zoom,
        snap: false,
        revision: studio.session().revision(),
        selected: &[],
        selected_frame: None,
        camera: studio.camera,
        symbols: None,
        declared: 0,
        minimap: false,
        popup_open: false,
        pointed: None,
        read_only: false,
        flags: Vec::new(),
        values: Vec::new(),
        lit: None,
        related: None,
        carried: false,
    }
    .into();
    canvas.as_widget().tag()
}

fn send(studio: &mut Studio, tree: &mut Tree, action: Action) {
    drop(studio.update(Message::File(action)));
    tree.diff(studio.view().as_widget());
}

#[test]
fn the_canvas_and_home_keep_their_state_out_of_sight() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    let tag = canvas_tag(&studio);
    let mut tree = Tree::new(studio.view().as_widget());
    let canvas = find(&mut tree, tag).ok_or(GraphError::MissingNode)?;
    canvas.state = State::new(Marker);

    send(&mut studio, &mut tree, Action::Hub(Msg::Home));
    let home = tree.children.get_mut(1).ok_or(GraphError::MissingNode)?;
    home.state = State::new(Marker);
    send(&mut studio, &mut tree, Action::Hub(Msg::New));
    assert!(tree.children.get(1).is_some_and(marked));
    send(&mut studio, &mut tree, Action::Hub(Msg::Cancel));
    assert!(tree.children.get(1).is_some_and(marked));
    send(&mut studio, &mut tree, Action::Hub(Msg::Resume));
    assert!(find(&mut tree, tag).is_some_and(|canvas| marked(canvas)));
    Ok(())
}

#[test]
fn a_closed_decision_owes_the_keyboard_to_the_page_it_was_opened_over() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    let preferences = Action::Command(FileCommand::Preferences);
    for open_hub in [false, true] {
        if open_hub {
            drop(studio.update(Message::File(Action::Hub(Msg::Home))));
        }
        drop(studio.update(Message::File(preferences.clone())));
        assert!(studio.files.invoker.is_some());
        drop(studio.update(Message::File(Action::Cancel)));
        assert!(studio.files.invoker.is_none());
    }
    Ok(())
}

#[test]
fn a_checkbox_is_reached_by_the_keyboard_where_buttons_are() {
    let plain: Element<'_, Message, iced::Theme, Renderer> = checkbox(false).into();
    let toggle = Some(Message::Snap);
    let reached = reachable(|| check("", false, toggle, checkbox(false)));
    assert!(plain.as_widget().tag() != reached.as_widget().tag());
    let outside = check("", false, Some(Message::Snap), checkbox(false));
    assert!(plain.as_widget().tag() == outside.as_widget().tag());
}

#[test]
fn the_hub_does_not_repeat_what_was_said_of_the_example() {
    assert_eq!(crate::studio::welcome::told(SAMPLE), "Ready");
    assert_eq!(
        crate::studio::welcome::told("Project closed"),
        "Project closed"
    );
}
