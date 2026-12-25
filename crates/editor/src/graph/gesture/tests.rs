use super::Interaction;
use crate::graph::geometry::{Minimap, NodeHit, anchor, bounds, hit_node, origin};
use crate::graph::shapes::values;
use crate::graph::{GraphView, Pointed};
use crate::studio::{GraphTab, Message, Slot, ValueMsg};
use iced::advanced::Shell;
use iced::advanced::widget::operation::Focusable;
use iced::{Event, Point, Rectangle, Size, Vector, mouse, window};
use std::cell::Cell;
use visual::graph::{Edit, GraphError, Kind, Node, NodeId, Pin, Position, Session};
use visual::semantic::Symbols;

const BOUNDS: Rectangle = Rectangle {
    x: 100.0,
    y: 100.0,
    width: 800.0,
    height: 500.0,
};

fn interaction() -> Interaction {
    Interaction {
        zoom: 1.0,
        offset: Vector::ZERO,
        ..Interaction::default()
    }
}

fn session(kind: Kind, position: Position) -> Result<(Session, NodeId), GraphError> {
    let mut session = Session::new(8, 16)?;
    let id = session
        .apply(session.revision(), Edit::Add(kind, position))?
        .ok_or(GraphError::MissingNode)?;
    Ok((session, id))
}

fn send(
    state: &mut Interaction,
    session: &Session,
    event: mouse::Event,
    screen: Point,
) -> Vec<Message> {
    send_flagged(state, session, event, screen, Vec::new())
}

fn send_flagged(
    state: &mut Interaction,
    session: &Session,
    event: mouse::Event,
    screen: Point,
    flags: Vec<crate::graph::Flag<'_>>,
) -> Vec<Message> {
    send_with(state, session, event, screen, flags, &Cell::new(None))
}

fn send_pointed(
    state: &mut Interaction,
    session: &Session,
    event: mouse::Event,
    screen: Point,
    pointed: &Cell<Option<Pointed>>,
) -> Vec<Message> {
    send_with(state, session, event, screen, Vec::new(), pointed)
}

fn send_with(
    state: &mut Interaction,
    session: &Session,
    event: mouse::Event,
    screen: Point,
    flags: Vec<crate::graph::Flag<'_>>,
    pointed: &Cell<Option<Pointed>>,
) -> Vec<Message> {
    let zoom = Cell::new(100);
    let view = GraphView {
        graph: session.graph(),
        tab: GraphTab::default(),
        zoom: &zoom,
        snap: false,
        revision: session.revision(),
        selected: &[],
        selected_frame: None,
        camera: Default::default(),
        minimap: true,
        popup_open: false,
        pointed: Some(pointed),
        read_only: false,
        flags,
        symbols: None,
        declared: 0,
        related: None,
        carried: false,
        values: Vec::new(),
        lit: None,
    };
    let mut messages = Vec::new();
    state.update(
        &view,
        &Event::Mouse(event),
        BOUNDS,
        mouse::Cursor::Available(screen),
        &mut Shell::new(&mut messages),
    );
    messages
}

fn press(button: mouse::Button) -> mouse::Event {
    mouse::Event::ButtonPressed(button)
}

fn release(button: mouse::Button) -> mouse::Event {
    mouse::Event::ButtonReleased(button)
}

fn at(point: Point) -> Point {
    point + Vector::new(BOUNDS.x, BOUNDS.y)
}

#[test]
fn marquee_released_outside_the_canvas_selects_up_to_the_edge() -> Result<(), GraphError> {
    let (session, _) = session(Kind::Health, Position::new(300, 200))?;
    let mut state = interaction();
    let left = mouse::Button::Left;
    drop(send(
        &mut state,
        &session,
        press(left),
        at(Point::new(20.0, 20.0)),
    ));
    let messages = send(
        &mut state,
        &session,
        release(left),
        Point::new(2000.0, 2000.0),
    );
    let area = messages.iter().find_map(|message| match message {
        Message::SelectArea(_, _, area, crate::studio::Combine::Replace) => Some(*area),
        _ => None,
    });
    assert_eq!(
        area,
        Some(Rectangle::new(
            Point::new(20.0, 20.0),
            Size::new(BOUNDS.width - 20.0, BOUNDS.height - 20.0)
        ))
    );
    assert!(state.active.is_none());
    Ok(())
}

#[test]
fn move_released_outside_the_canvas_is_cancelled() -> Result<(), GraphError> {
    let (session, _) = session(Kind::Health, Position::new(300, 200))?;
    let mut state = interaction();
    let left = mouse::Button::Left;
    drop(send(
        &mut state,
        &session,
        press(left),
        at(Point::new(360.0, 215.0)),
    ));
    let messages = send(
        &mut state,
        &session,
        release(left),
        Point::new(2000.0, 2000.0),
    );
    assert!(messages.is_empty());
    assert!(state.active.is_none());
    Ok(())
}

#[test]
fn clicking_a_pin_without_dragging_is_not_a_rejection() -> Result<(), GraphError> {
    let (session, id) = session(Kind::Health, Position::new(300, 200))?;
    let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
    let pin = at(anchor(node, origin(node), true, 0));
    let mut state = interaction();
    let left = mouse::Button::Left;
    drop(send(&mut state, &session, press(left), pin));
    let messages = send(&mut state, &session, release(left), pin);
    assert!(messages.is_empty());
    Ok(())
}

#[test]
fn minimap_occludes_context_targets() -> Result<(), GraphError> {
    let (session, _) = session(Kind::Health, Position::new(300, 200))?;
    let map = Minimap::new(session.graph(), BOUNDS).ok_or(GraphError::MissingNode)?;
    let mut state = interaction();
    let right = mouse::Button::Right;
    drop(send(&mut state, &session, press(right), map.rect.center()));
    let messages = send(&mut state, &session, release(right), map.rect.center());
    assert!(
        !messages
            .iter()
            .any(|message| matches!(message, Message::OpenContext(_)))
    );
    assert!(state.active.is_none());
    Ok(())
}

#[test]
fn minimap_occludes_link_targets() -> Result<(), GraphError> {
    let (mut session, source) = session(Kind::Health, Position::new(100, 100))?;
    let target = session
        .apply(
            session.revision(),
            Edit::Add(Kind::Subtract, Position::new(700, 400)),
        )?
        .ok_or(GraphError::MissingNode)?;
    let graph = session.graph();
    let from = graph.node(source).ok_or(GraphError::MissingNode)?;
    let to = graph.node(target).ok_or(GraphError::MissingNode)?;
    let start = at(anchor(from, origin(from), true, 0));
    let hidden = anchor(to, origin(to), false, 0);
    let map = Minimap::new(graph, BOUNDS).ok_or(GraphError::MissingNode)?;
    assert!(map.rect.contains(at(hidden)));
    let mut state = interaction();
    let left = mouse::Button::Left;
    drop(send(&mut state, &session, press(left), start));
    let messages = send(&mut state, &session, release(left), at(hidden));
    assert!(messages.is_empty());
    Ok(())
}

#[test]
fn window_focus_loss_cancels_the_gesture_and_keeps_keyboard_focus() -> Result<(), GraphError> {
    let (session, _) = session(Kind::Health, Position::new(300, 200))?;
    let mut state = interaction();
    state.focus();
    drop(send(
        &mut state,
        &session,
        press(mouse::Button::Left),
        at(Point::new(360.0, 215.0)),
    ));
    assert!(state.active.is_some());
    let zoom = Cell::new(100);
    let view = GraphView {
        graph: session.graph(),
        tab: GraphTab::default(),
        zoom: &zoom,
        snap: false,
        revision: session.revision(),
        selected: &[],
        selected_frame: None,
        camera: Default::default(),
        minimap: true,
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
    let mut messages = Vec::new();
    state.update(
        &view,
        &Event::Window(window::Event::Unfocused),
        BOUNDS,
        mouse::Cursor::Unavailable,
        &mut Shell::new(&mut messages),
    );
    assert!(state.active.is_none());
    assert!(state.is_focused());
    Ok(())
}

#[test]
fn wheel_zoom_keeps_the_world_point_under_the_cursor() -> Result<(), GraphError> {
    let (session, _) = session(Kind::Branch, Position::new(0, 0))?;
    let screen = Point::new(613.25, 287.75);
    for notches in [-12.0, -3.5, -0.25, 0.25, 1.0, 4.9, 12.0] {
        let mut state = interaction();
        let before = state.world(screen);
        let delta = mouse::ScrollDelta::Lines { x: 0.0, y: notches };
        send(
            &mut state,
            &session,
            mouse::Event::WheelScrolled { delta },
            at(screen),
        );
        let after = state.world(screen);
        assert!((after.x - before.x).abs() < 0.01);
        assert!((after.y - before.y).abs() < 0.01);
    }
    Ok(())
}

#[test]
fn body_hits_match_painted_bounds_at_every_admitted_scale() -> Result<(), GraphError> {
    let (session, id) = session(Kind::Branch, Position::new(137, 91))?;
    let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
    let rect = bounds(node);
    for zoom in [0.2, 0.25, 0.5, 1.0, 1.35, 2.0, 2.5] {
        let state = Interaction {
            zoom,
            offset: Vector::new(31.5, -12.25),
            ..Interaction::default()
        };
        let project = |x: f32, y: f32| Point::new(x * zoom + 31.5, y * zoom - 12.25);
        let inside = state.world(project(rect.center_x(), rect.y + 10.0));
        assert!(matches!(
            hit_node(session.graph(), inside, 0.1),
            Some(NodeHit::Body(hit)) if hit.id() == id
        ));
        let outside = state.world(project(rect.center_x(), rect.y - 2.0));
        assert!(hit_node(session.graph(), outside, 0.1).is_none());
    }
    Ok(())
}

#[test]
fn every_pin_of_every_kind_is_hit_at_every_admitted_scale() -> Result<(), GraphError> {
    for kind in Kind::ALL {
        let (session, id) = session(kind, Position::new(-53, 219))?;
        let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
        for (output, pins) in [(false, kind.inputs()), (true, kind.outputs())] {
            for (index, spec) in pins.iter().enumerate() {
                let world = anchor(node, origin(node), output, index);
                for zoom in [0.2, 0.25, 0.5, 1.0, 1.35, 2.0, 2.5] {
                    let state = Interaction {
                        zoom,
                        offset: Vector::new(31.5, -12.25),
                        ..Interaction::default()
                    };
                    let screen = Point::new(world.x * zoom + 31.5, world.y * zoom - 12.25);
                    assert!(matches!(
                        hit_node(session.graph(), state.world(screen), 1.0),
                        Some(NodeHit::Pin(hit, side))
                            if hit.node == id && hit.pin == spec.pin && side == output
                    ));
                }
            }
        }
    }
    Ok(())
}

mod aids;
mod hover;
mod pointed;
mod selection;
mod wiring;

/// What a press on `area` of a node of `kind` asks to write, at `zoom`.
fn asked_at(
    kind: Kind,
    zoom: f32,
    area: impl Fn(&Node) -> Option<Rectangle>,
) -> Result<Option<Slot>, GraphError> {
    let (session, id) = session(kind, Position::new(0, 0))?;
    let node = session.graph().node(id).ok_or(GraphError::MissingNode)?;
    let area = area(node).ok_or(GraphError::InvalidPin)?;
    let corner = origin(node) + (area.center() - Point::ORIGIN);
    let symbols = Symbols::default();
    let cell = Cell::new(100);
    let view = GraphView {
        graph: session.graph(),
        tab: GraphTab::default(),
        zoom: &cell,
        snap: false,
        revision: session.revision(),
        selected: &[],
        selected_frame: None,
        camera: Default::default(),
        minimap: false,
        popup_open: false,
        pointed: None,
        read_only: false,
        flags: Vec::new(),
        related: None,
        carried: false,
        values: Vec::new(),
        lit: None,
        symbols: Some(&symbols),
        declared: 0,
    };
    let mut messages = Vec::new();
    let screen = Point::new(BOUNDS.x + corner.x * zoom, BOUNDS.y + corner.y * zoom);
    let mut state = interaction();
    state.zoom = zoom;
    state.update(
        &view,
        &Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        BOUNDS,
        mouse::Cursor::Available(screen),
        &mut Shell::new(&mut messages),
    );
    Ok(messages.iter().find_map(|message| match message {
        Message::Given(ValueMsg::Ask(asked)) => Some(asked.slot),
        _ => None,
    }))
}

#[test]
fn a_press_on_a_value_that_is_drawn_asks_for_it() -> Result<(), GraphError> {
    let input = |node: &Node| values::place(node, 0);
    let asked = asked_at(Kind::Subtract, 1.0, input)?;
    assert!(matches!(asked, Some(Slot::Input(input)) if input.pin == Pin::Left));
    // From far away the value of an input is not drawn, so nothing hides there.
    assert_eq!(asked_at(Kind::Subtract, 0.5, input)?, None);
    let kind = Kind::Literal(visual::graph::DataType::Float);
    for zoom in [1.0, 0.5, 2.0] {
        let asked = asked_at(kind, zoom, values::literal_place)?;
        assert!(matches!(asked, Some(Slot::Literal(_))), "{zoom}");
    }
    Ok(())
}
