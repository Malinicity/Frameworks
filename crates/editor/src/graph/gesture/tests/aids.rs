//! Letters held over the empty canvas, and the canvas that follows a drag to
//! its edge.

use super::super::held::Made;
use super::{BOUNDS, at, interaction, press, release, send, session};
use crate::graph::{CameraAction, GraphView};
use crate::studio::{Command, GraphTab, Message};
use iced::advanced::Shell;
use iced::keyboard::key::{Code, Physical};
use iced::keyboard::{Event as Keys, Key, Location, Modifiers};
use iced::{Event, Point, Vector, mouse, window};
use std::cell::Cell;
use std::time::{Duration, Instant};
use visual::graph::{GraphError, Kind, Position, Session};

fn deliver(
    state: &mut super::Interaction,
    session: &Session,
    event: Event,
    screen: Point,
) -> Vec<Message> {
    delivered(state, session, event, screen, false)
}

/// As `deliver`, with a variable of the project tree being dragged or not.
fn delivered(
    state: &mut super::Interaction,
    session: &Session,
    event: Event,
    screen: Point,
    carried: bool,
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
        minimap: false,
        popup_open: false,
        pointed: None,
        read_only: false,
        flags: Vec::new(),
        symbols: None,
        declared: 0,
        related: None,
        carried,
        values: Vec::new(),
        lit: None,
    };
    let mut messages = Vec::new();
    state.update(
        &view,
        &event,
        BOUNDS,
        mouse::Cursor::Available(screen),
        &mut Shell::new(&mut messages),
    );
    messages
}

fn key(letter: &str, code: Code, down: bool) -> Event {
    let character = Key::Character(letter.into());
    Event::Keyboard(if down {
        Keys::KeyPressed {
            key: character.clone(),
            modified_key: character,
            physical_key: Physical::Code(code),
            location: Location::Standard,
            modifiers: Modifiers::default(),
            text: None,
            repeat: false,
        }
    } else {
        Keys::KeyReleased {
            key: character.clone(),
            modified_key: character,
            physical_key: Physical::Code(code),
            location: Location::Standard,
            modifiers: Modifiers::default(),
        }
    })
}

const EMPTY: Point = Point::new(200.0, 200.0);

#[test]
fn a_letter_held_while_the_canvas_is_clicked_makes_its_node() -> Result<(), GraphError> {
    let (session, _) = session(Kind::Health, Position::new(600, 400))?;
    let mut state = interaction();
    state.focused = true;
    let left = mouse::Button::Left;
    let down = deliver(&mut state, &session, key("b", Code::KeyB, true), at(EMPTY));
    assert!(down.is_empty(), "{down:?}");
    let clicked = send(&mut state, &session, press(left), at(EMPTY));
    assert!(
        clicked.iter().any(|message| matches!(
            message,
            Message::Create(_, _, Made::Branch, position) if *position == Position::new(200, 200)
        )),
        "{clicked:?}"
    );
    assert!(state.active.is_none());
    drop(send(&mut state, &session, release(left), at(EMPTY)));
    let up = deliver(&mut state, &session, key("b", Code::KeyB, false), at(EMPTY));
    assert!(up.is_empty(), "{up:?}");
    Ok(())
}

#[test]
fn a_paste_by_key_lands_under_the_pointer() -> Result<(), GraphError> {
    let (session, _) = session(Kind::Health, Position::new(600, 400))?;
    let mut state = interaction();
    state.focused = true;
    let mut paste = key("v", Code::KeyV, true);
    if let Event::Keyboard(Keys::KeyPressed { modifiers, .. }) = &mut paste {
        *modifiers = Modifiers::CTRL;
    }
    let said = deliver(&mut state, &session, paste, at(EMPTY));
    assert!(
        matches!(
            said.as_slice(),
            [Message::Shortcut(Command::Paste(Some(position)))]
                if *position == Position::new(200, 200)
        ),
        "{said:?}"
    );
    Ok(())
}

#[test]
fn a_letter_released_without_a_click_keeps_its_command() -> Result<(), GraphError> {
    let (session, _) = session(Kind::Health, Position::new(600, 400))?;
    let mut state = interaction();
    state.focused = true;
    let down = deliver(&mut state, &session, key("f", Code::KeyF, true), at(EMPTY));
    assert!(down.is_empty(), "{down:?}");
    let up = deliver(&mut state, &session, key("f", Code::KeyF, false), at(EMPTY));
    assert!(
        matches!(
            up.as_slice(),
            [Message::Shortcut(Command::Camera(
                CameraAction::FrameSelection
            ))]
        ),
        "{up:?}"
    );
    Ok(())
}

#[test]
fn a_drag_held_at_the_edge_brings_the_canvas_along() -> Result<(), GraphError> {
    let (session, id) = session(Kind::Health, Position::new(300, 200))?;
    let mut state = interaction();
    let left = mouse::Button::Left;
    drop(send(
        &mut state,
        &session,
        press(left),
        at(Point::new(360.0, 215.0)),
    ));
    let near = at(Point::new(BOUNDS.width - 2.0, 215.0));
    let moved = mouse::Event::CursorMoved { position: near };
    drop(send(&mut state, &session, moved, near));
    let start = Instant::now();
    for step in 0..4 {
        let now = start + Duration::from_millis(16 * step);
        let tick = Event::Window(window::Event::RedrawRequested(now));
        drop(deliver(&mut state, &session, tick, near));
    }
    assert!(state.offset.x < -5.0, "{:?}", state.offset);
    assert_eq!(state.offset.y, 0.0);
    let messages = send(&mut state, &session, release(left), near);
    let x = messages.iter().find_map(|message| match message {
        Message::MoveGroup(_, _, moved, position) if *moved == id => Some(position.x()),
        _ => None,
    });
    // Where the pointer is now is further along the graph than where it was.
    assert!(
        x.is_some_and(|x| x > 300 + (BOUNDS.width - 362.0) as i32 + 5),
        "{x:?}"
    );
    Ok(())
}

#[test]
fn the_canvas_stays_when_nothing_is_dragged_or_the_pointer_is_inside() -> Result<(), GraphError> {
    let (session, _) = session(Kind::Health, Position::new(300, 200))?;
    let mut state = interaction();
    let near = at(Point::new(BOUNDS.width - 2.0, 215.0));
    let start = Instant::now();
    for step in 0..3 {
        let now = start + Duration::from_millis(16 * step);
        let tick = Event::Window(window::Event::RedrawRequested(now));
        drop(deliver(&mut state, &session, tick, near));
    }
    assert_eq!(state.offset, Vector::ZERO);
    let left = mouse::Button::Left;
    drop(send(
        &mut state,
        &session,
        press(left),
        at(Point::new(360.0, 215.0)),
    ));
    for step in 0..3 {
        let now = start + Duration::from_millis(16 * step);
        let tick = Event::Window(window::Event::RedrawRequested(now));
        drop(deliver(
            &mut state,
            &session,
            tick,
            at(Point::new(400.0, 215.0)),
        ));
    }
    assert_eq!(state.offset, Vector::ZERO);
    Ok(())
}

#[test]
fn a_variable_dropped_on_the_canvas_leaves_it_the_keyboard() -> Result<(), GraphError> {
    let (session, _) = session(Kind::Branch, Position::new(0, 0))?;
    let mut state = interaction();
    let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    let sent = delivered(&mut state, &session, release, at(EMPTY), true);
    // The focus goes first: what follows it may offer a choice, which
    // a later message would close.
    assert!(
        matches!(sent.as_slice(), [Message::FocusCanvas, Message::Declare(_)]),
        "{sent:?}"
    );
    assert!(state.focused);
    Ok(())
}
