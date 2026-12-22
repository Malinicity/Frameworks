//! The keyboard given back to a control, and a control scrolled into sight,
//! against stand-ins for what Iced walks.

use super::super::{give_back, hold, reveal};
use crate::studio::Message;
use iced::advanced::widget::operation::{Focusable, Operation, Outcome, Scrollable};
use iced::widget::scrollable::{AbsoluteOffset, RelativeOffset};
use iced::{Rectangle, Vector};
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;

#[derive(Default)]
struct Control(bool);

impl Focusable for Control {
    fn is_focused(&self) -> bool {
        self.0
    }

    fn focus(&mut self) {
        self.0 = true;
    }

    fn unfocus(&mut self) {
        self.0 = false;
    }
}

/// How far it was asked to move.
#[derive(Default)]
struct Pane(f32);

impl Scrollable for Pane {
    fn snap_to(&mut self, _: RelativeOffset<Option<f32>>) {}

    fn scroll_to(&mut self, _: AbsoluteOffset<Option<f32>>) {}

    fn scroll_by(&mut self, offset: AbsoluteOffset, _: Rectangle, _: Rectangle) {
        self.0 += offset.y;
    }
}

fn walk(operation: &mut impl Operation<Message>, controls: &mut [Control]) {
    for control in controls {
        operation.focusable(None, Rectangle::default(), control);
    }
}

fn focused(controls: &[Control]) -> Vec<bool> {
    controls.iter().map(|control| control.0).collect()
}

#[test]
fn the_control_that_had_the_keyboard_gets_it_back() {
    let mut controls = [Control::default(), Control(true), Control::default()];
    let place = Arc::new(AtomicUsize::new(0));
    walk(&mut hold(Arc::clone(&place)), &mut controls);
    assert_eq!(focused(&controls), [false, false, false]);
    walk(&mut give_back(place), &mut controls);
    assert_eq!(focused(&controls), [false, true, false]);
    // Nothing had it: what has it now keeps it.
    walk(&mut give_back(Arc::default()), &mut controls);
    assert_eq!(focused(&controls), [false, true, false]);
}

/// How far a pane of 100 that is scrolled `moved` is moved to show a control of
/// 20 at `at` of its content.
fn shown(at: f32, moved: f32) -> f32 {
    let bounds = Rectangle {
        x: 0.0,
        y: 50.0,
        width: 100.0,
        height: 100.0,
    };
    let control = Rectangle {
        y: at,
        height: 20.0,
        ..bounds
    };
    let translation = Vector::new(0.0, moved);
    let mut pane = Pane::default();
    let mut held = Control(true);
    let mut find = reveal::reveal::<Message>();
    find.scrollable(None, bounds, bounds, translation, &mut pane);
    find.traverse(&mut |find| find.focusable(None, control, &mut held));
    if let Outcome::Chain(mut scroll) = find.finish() {
        scroll.scrollable(None, bounds, bounds, translation, &mut pane);
    }
    pane.0
}

#[test]
fn a_focused_control_is_scrolled_into_sight_and_no_further() {
    assert_eq!(shown(60.0, 0.0), 0.0);
    assert_eq!(shown(200.0, 0.0), 70.0);
    assert_eq!(shown(60.0, 90.0), -80.0);
}
