//! Gestures as the events the canvas gets, carried out through the messages of the editor.

use super::super::picture::Picture;
use super::Hand;
use crate::studio::contents::{Msg as Content, WidgetMsg};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::designer::{Msg, Shown, places};
use crate::studio::{Message, Studio};
use builder::{Paint, PreviewControl, Screen, ViewRect, ViewSize};
use iced::keyboard::{self, Key, key::Named};
use iced::mouse::{self, Button, Cursor};
use iced::widget::canvas::Program;
use iced::{Event, Point, Rectangle, window};
use visual::graph::GraphError;
use visual::semantic::{PartId, Widget, WidgetClass};

type Outcome = Result<(), &'static str>;

/// Half the size of the canvas, eight pixels in.
const BOUNDS: Rectangle = Rectangle {
    x: 100.0,
    y: 50.0,
    width: 416.0,
    height: 316.0,
};

fn widget(studio: &mut Studio, message: WidgetMsg) {
    drop(studio.update(Message::Content(Content::Widget(message))));
}

fn control(path: &str, [x, y, width, height]: [f64; 4], visible: bool) -> PreviewControl {
    PreviewControl {
        path: String::from(path),
        class: String::from("Control"),
        rect: ViewRect {
            x,
            y,
            width,
            height,
        },
        visible,
        text: String::new(),
        paint: Paint::default(),
    }
}

fn held(studio: &Studio) -> Result<&Widget, &'static str> {
    let content = studio.content().ok_or("nothing shown")?;
    content.widget().ok_or("no widget")
}

/// A panel over the left half, a button on it and a hidden label over both, pictured.
fn made() -> Result<(Studio, PartId, PartId), &'static str> {
    let mut studio = Studio::new().map_err(GraphError::message)?;
    studio.workspace.create().map_err(GraphError::message)?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Widget))));
    studio.snap = false;
    widget(&mut studio, WidgetMsg::Add(WidgetClass::Panel));
    widget(&mut studio, WidgetMsg::Add(WidgetClass::Button));
    widget(&mut studio, WidgetMsg::Open(PartId(1)));
    widget(&mut studio, WidgetMsg::Add(WidgetClass::Label));
    let controls = vec![
        control(".", [0.0, 0.0, 800.0, 600.0], true),
        control("Panel", [0.0, 0.0, 400.0, 300.0], true),
        control("Panel/Button", [0.0, 0.0, 100.0, 40.0], true),
        control("Label", [0.0, 0.0, 400.0, 300.0], false),
        // Made by hand in the class: no control of the tree.
        control("Extra", [700.0, 500.0, 100.0, 100.0], true),
    ];
    pictured(&mut studio, controls)?;
    Ok((studio, PartId(2), PartId(3)))
}

/// Answer a run of the widget as it is now with `controls`.
fn pictured(studio: &mut Studio, controls: Vec<PreviewControl>) -> Outcome {
    let of = studio.widget_shown().ok_or("no widget is shown")?;
    let source = studio.workspace.source(None).ok_or("no source")?;
    let (token, _) = studio.designer.begin(of, source);
    let built = held(studio)?.clone();
    studio.designer.keep(built, true);
    let shown = Shown {
        screen: Screen::plain(ViewSize {
            width: 800,
            height: 600,
        }),
        controls,
        fonts: Vec::new(),
        withheld: Vec::new(),
        pixels: None,
    };
    drop(studio.update(Message::Designer(Msg::Laid(token, Ok(shown)))));
    Ok(())
}

/// Give `event` with the pointer at `at` of the bounds to the canvas, as it is now, and
/// what it says to the editor.
fn send(studio: &mut Studio, hand: &mut Hand, event: Event, at: Point) -> Outcome {
    let message = {
        let widget = held(studio)?;
        let chosen = studio.contents.widget.chosen(widget).ok_or("no control")?;
        let picture = studio.designer.picture().ok_or("no picture")?;
        let shown = picture.laid.as_ref().map_err(|_| "refused")?;
        let built = picture.built.as_ref().map_or(widget, |built| built);
        let picture = Picture {
            screen: shown.screen,
            controls: &shown.controls,
            fonts: &shown.fonts,
            drawn: shown.pixels.is_some(),
            widget,
            chosen: chosen.id,
            built,
            places: places(shown, built, widget),
            arranges: picture.built.is_some(),
            snap: studio.snap,
            carried: studio.designer.carried,
            keys: true,
        };
        let cursor = Cursor::Available(Point::new(BOUNDS.x + at.x, BOUNDS.y + at.y));
        let action = picture.update(hand, &event, BOUNDS, cursor);
        action.and_then(|action| action.into_inner().0)
    };
    if let Some(message) = message {
        drop(studio.update(message));
    }
    Ok(())
}

fn press() -> Event {
    Event::Mouse(mouse::Event::ButtonPressed(Button::Left))
}

fn release() -> Event {
    Event::Mouse(mouse::Event::ButtonReleased(Button::Left))
}

fn moved(at: Point) -> Event {
    let position = Point::new(BOUNDS.x + at.x, BOUNDS.y + at.y);
    Event::Mouse(mouse::Event::CursorMoved { position })
}

fn key(named: Named) -> Event {
    let key = Key::Named(named);
    Event::Keyboard(keyboard::Event::KeyPressed {
        modified_key: key.clone(),
        key,
        physical_key: keyboard::key::Physical::Code(keyboard::key::Code::Escape),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::NONE,
        text: None,
        repeat: false,
    })
}

fn drag(studio: &mut Studio, hand: &mut Hand, from: Point, to: Point) -> Outcome {
    send(studio, hand, press(), from)?;
    send(studio, hand, moved(to), to)?;
    send(studio, hand, release(), to)
}

/// Where the canvas point is in the bounds.
fn at(x: f32, y: f32) -> Point {
    Point::new(8.0 + x / 2.0, 8.0 + y / 2.0)
}

fn offsets(studio: &Studio, node: PartId) -> Result<[f64; 4], &'static str> {
    let offsets = held(studio)?.node(node).ok_or("gone")?.offsets;
    Ok([offsets.left, offsets.top, offsets.right, offsets.bottom].map(|side| side.get()))
}

fn chosen(studio: &Studio) -> Option<PartId> {
    let widget = held(studio).ok()?;
    studio.contents.widget.chosen(widget).map(|node| node.id)
}

fn undo(studio: &mut Studio) {
    drop(studio.update(Message::Undo));
}

#[test]
fn a_drag_moves_a_control_smaller_than_its_handles() -> Outcome {
    let (mut studio, _, button) = made()?;
    let mut hand = Hand::default();
    // 20 by 10 in the panel, then no size at all, and then under a root and a
    // panel without one either, so no control is under the pointer.
    let sizes = [(40.0, 20.0, 800.0), (0.0, 0.0, 800.0), (0.0, 0.0, 0.0)];
    for (width, height, around) in sizes {
        let controls = vec![
            control(".", [0.0, 0.0, around, around], true),
            control("Panel", [0.0, 0.0, around / 2.0, around / 2.0], true),
            control("Panel/Button", [200.0, 100.0, width, height], true),
        ];
        pictured(&mut studio, controls)?;
        widget(&mut studio, WidgetMsg::Open(button));
        // Above the middle, where a handle stood while they were over the control.
        let from = if height > 0.0 {
            at(220.0, 106.0)
        } else {
            at(200.0, 100.0)
        };
        let to = Point::new(from.x + 20.0, from.y + 20.0);
        drag(&mut studio, &mut hand, from, to)?;
        assert_eq!(chosen(&studio), Some(button));
        assert_eq!(offsets(&studio, button)?, [40.0; 4]);
        undo(&mut studio);
    }
    Ok(())
}

#[test]
fn a_click_chooses_the_control_on_top_and_a_drag_of_the_chosen_keeps_it() -> Outcome {
    let (mut studio, panel, button) = made()?;
    let mut hand = Hand::default();
    // The hidden label is over everything here and is not chosen.
    send(&mut studio, &mut hand, press(), at(10.0, 10.0))?;
    send(&mut studio, &mut hand, release(), at(10.0, 10.0))?;
    assert_eq!(chosen(&studio), Some(button));
    widget(&mut studio, WidgetMsg::Open(panel));
    // A drag from the button moves the chosen panel that holds it.
    drag(&mut studio, &mut hand, at(10.0, 10.0), at(30.0, 50.0))?;
    assert_eq!(chosen(&studio), Some(panel));
    assert_eq!(offsets(&studio, panel)?, [20.0, 40.0, 20.0, 40.0]);
    assert_eq!(offsets(&studio, button)?, [0.0; 4]);
    undo(&mut studio);
    assert_eq!(offsets(&studio, panel)?, [0.0; 4]);
    // Without a drag the button is chosen after all.
    send(&mut studio, &mut hand, press(), at(10.0, 10.0))?;
    send(&mut studio, &mut hand, release(), at(10.0, 10.0))?;
    assert_eq!(chosen(&studio), Some(button));
    Ok(())
}

#[test]
fn escape_and_losing_the_window_give_up_a_drag_without_a_change() -> Outcome {
    let (mut studio, _, button) = made()?;
    let mut hand = Hand::default();
    for gone in [key(Named::Escape), Event::Window(window::Event::Unfocused)] {
        send(&mut studio, &mut hand, press(), at(10.0, 10.0))?;
        send(
            &mut studio,
            &mut hand,
            moved(at(60.0, 60.0)),
            at(60.0, 60.0),
        )?;
        send(&mut studio, &mut hand, gone, at(60.0, 60.0))?;
        send(&mut studio, &mut hand, release(), at(60.0, 60.0))?;
        assert_eq!(offsets(&studio, button)?, [0.0; 4]);
    }
    Ok(())
}

#[test]
fn a_handle_resizes_the_arrows_nudge_and_each_is_one_step() -> Outcome {
    let (mut studio, _, button) = made()?;
    widget(&mut studio, WidgetMsg::Open(button));
    let mut hand = Hand::default();
    // The bottom right corner of the button.
    drag(&mut studio, &mut hand, at(100.0, 40.0), at(120.0, 60.0))?;
    assert_eq!(offsets(&studio, button)?, [0.0, 0.0, 120.0, 60.0]);
    send(&mut studio, &mut hand, key(Named::ArrowRight), at(5.0, 5.0))?;
    assert_eq!(offsets(&studio, button)?, [4.0, 0.0, 124.0, 60.0]);
    undo(&mut studio);
    assert_eq!(offsets(&studio, button)?, [0.0, 0.0, 120.0, 60.0]);
    undo(&mut studio);
    assert_eq!(offsets(&studio, button)?, [0.0; 4]);
    Ok(())
}

#[test]
fn a_class_dragged_from_the_list_is_made_where_it_is_dropped() -> Outcome {
    let (mut studio, panel, _) = made()?;
    let mut hand = Hand::default();
    let carry = |studio: &mut Studio| {
        let take = Msg::Carry(WidgetClass::ProgressBar);
        drop(studio.update(Message::Designer(take)));
    };
    let count = held(&studio)?.nodes.len();
    carry(&mut studio);
    // Let go outside the picture.
    send(&mut studio, &mut hand, release(), Point::new(-20.0, -20.0))?;
    assert_eq!(studio.designer.carried, None);
    assert_eq!(held(&studio)?.nodes.len(), count);
    carry(&mut studio);
    send(&mut studio, &mut hand, release(), at(200.0, 100.0))?;
    assert_eq!(studio.designer.carried, None);
    let widget = held(&studio)?;
    assert_eq!(widget.nodes.len(), count + 1);
    let made = chosen(&studio).ok_or("none chosen")?;
    let node = widget.node(made).ok_or("gone")?;
    assert_eq!(
        (node.class, node.parent),
        (WidgetClass::ProgressBar, Some(panel))
    );
    assert_eq!(offsets(&studio, made)?, [200.0, 100.0, 240.0, 140.0]);
    Ok(())
}

#[test]
fn a_drag_a_container_does_not_allow_changes_nothing_and_says_why() -> Outcome {
    let (mut studio, panel, button) = made()?;
    widget(&mut studio, WidgetMsg::Open(panel));
    widget(&mut studio, WidgetMsg::Add(WidgetClass::VBox));
    let list = chosen(&studio).ok_or("no list")?;
    widget(&mut studio, WidgetMsg::Open(button));
    widget(&mut studio, WidgetMsg::Reparent(list));
    let controls = vec![
        control(".", [0.0, 0.0, 800.0, 600.0], true),
        control("Panel", [0.0, 0.0, 400.0, 300.0], true),
        control("Panel/VBoxContainer", [0.0, 0.0, 100.0, 40.0], true),
        control("Panel/VBoxContainer/Button", [0.0, 0.0, 100.0, 40.0], true),
    ];
    pictured(&mut studio, controls)?;
    let before = held(&studio)?.clone();
    let mut hand = Hand::default();
    // Inside its list, where nothing else would take it.
    drag(&mut studio, &mut hand, at(10.0, 10.0), at(30.0, 20.0))?;
    assert_eq!(held(&studio)?, &before);
    assert!(
        studio
            .declarations
            .error
            .is_some_and(|why| why.contains("container"))
    );
    Ok(())
}
