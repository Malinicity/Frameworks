use crate::access::{Behavior, Collect, Signal, Snapshot};
use crate::graph::GraphView;
use crate::studio::{Menu, Message, Studio};
use accesskit::{Role, Toggled};
use iced::advanced::widget::Operation;
use iced::advanced::widget::operation::{Outcome, black_box};
use iced::{Rectangle, Size, Vector};
use visual::graph::GraphError;

#[test]
fn publishing_the_tree_leaves_an_open_menu_open() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    drop(studio.update(Message::Menu(Menu::File)));
    for signal in [
        Signal::Stirred,
        Signal::Scale(1.5),
        Signal::Walked(Snapshot::default()),
    ] {
        drop(studio.update(Message::Access(signal)));
        assert_eq!(studio.menu, Some(Menu::File));
    }
    Ok(())
}

fn published(studio: &Studio) -> Snapshot {
    let mut walk = Collect::default();
    let view = GraphView {
        graph: studio.session().graph(),
        tab: studio.workspace.active,
        zoom: &studio.zoom,
        snap: studio.snap,
        revision: studio.session().revision(),
        selected: &studio.selection,
        selected_frame: studio.selected_frame,
        camera: studio.camera,
        minimap: studio.minimap,
        popup_open: false,
        pointed: None,
        read_only: false,
        flags: Vec::new(),
        related: None,
        carried: false,
        values: Vec::new(),
        lit: None,
        symbols: None,
        declared: 0,
    };
    let bounds = Rectangle::with_size(Size::new(900.0, 600.0));
    crate::graph::describe(&view, Vector::ZERO, 1.0, bounds, &mut black_box(&mut walk));
    match walk.finish() {
        Outcome::Some(snapshot) => snapshot,
        _ => Snapshot::default(),
    }
}

/// Activates the control whose name starts and ends as given.
fn press(studio: &mut Studio, start: &str, end: &str) -> bool {
    let tree = published(studio);
    let named = tree.nodes.iter().find(|(_, node)| {
        let name = node.label();
        name.is_some_and(|name| name.starts_with(start) && name.ends_with(end))
    });
    let message = named.and_then(|(id, _)| {
        tree.behaviors
            .iter()
            .find_map(|(at, behavior)| match behavior {
                Behavior::Press(message) if at == id => Some(message.as_ref().clone()),
                _ => None,
            })
    });
    match message {
        Some(message) => {
            drop(studio.update(message));
            true
        }
        None => false,
    }
}

fn names(studio: &Studio, part: &str) -> bool {
    let tree = published(studio);
    let mut labels = tree.nodes.iter().filter_map(|(_, node)| node.label());
    labels.any(|label| label.contains(part))
}

const HEALTH_VALUE: &str = "Set health, input health";

#[test]
fn a_node_is_described_with_its_pins_and_what_feeds_them() -> Result<(), GraphError> {
    let studio = Studio::new()?;
    let tree = published(&studio);
    let select = tree.nodes.iter().find(|(_, node)| {
        node.role() == Role::CheckBox && node.label() == Some("Select Set health")
    });
    assert!(select.is_some_and(|(_, node)| node.toggled() == Some(Toggled::True)));
    assert!(names(
        &studio,
        "Set health, input health, f64, connected to"
    ));
    assert!(names(&studio, "Disconnect Set health, input health, from"));
    Ok(())
}

#[test]
fn a_connection_is_removed_and_made_again_by_activating_controls() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    let links = studio.session().graph().edges().count();
    assert!(press(
        &mut studio,
        "Disconnect Set health, input health",
        ""
    ));
    assert_eq!(studio.session().graph().edges().count(), links - 1);
    assert!(names(
        &studio,
        "Set health, input health, f64, not connected"
    ));
    assert!(press(&mut studio, "Subtract", ", output Result, f64"));
    assert_eq!(studio.status, "Connection started · choose an input pin");
    assert!(press(&mut studio, HEALTH_VALUE, ""));
    assert_eq!(studio.session().graph().edges().count(), links);
    assert!(names(
        &studio,
        "Set health, input health, f64, connected to"
    ));
    Ok(())
}

#[test]
fn activating_the_same_pin_twice_abandons_the_connection() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    let revision = studio.session().revision();
    assert!(press(&mut studio, HEALTH_VALUE, ""));
    assert!(press(&mut studio, HEALTH_VALUE, ""));
    assert_eq!(studio.status, "Connection abandoned");
    assert_eq!(studio.session().revision(), revision);
    Ok(())
}

#[test]
fn an_incompatible_pin_is_refused_with_a_reason() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    let links = studio.session().graph().edges().count();
    assert!(press(&mut studio, "Subtract", ", output Result, f64"));
    assert!(press(&mut studio, "Set health, input Exec", ""));
    assert_eq!(studio.session().graph().edges().count(), links);
    assert_eq!(studio.status, GraphError::IncompatibleType.message());
    Ok(())
}

#[test]
fn a_provider_that_cannot_be_attached_is_reported() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    drop(studio.update(Message::Access(Signal::Unavailable)));
    assert_eq!(studio.status, "Screen reader support could not be started");
    Ok(())
}
