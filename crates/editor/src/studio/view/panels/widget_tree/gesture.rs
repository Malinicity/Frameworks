//! The hand on the picture: a press chooses, a drag moves or resizes, and letting go says
//! what was done. Nothing is edited before that, so Escape or losing the window changes
//! nothing.
//!
//! As in the designer of Unreal, a press inside the chosen control on something it holds
//! drags the chosen one, and chooses the other only when let go without a drag.

use super::picture::Picture;
use super::{mapping::Mapping, say};
use crate::studio::Message;
use crate::studio::contents::WidgetMsg;
use crate::studio::designer::{GRID, Msg};
use iced::keyboard::{self, Key, key::Named};
use iced::mouse::{self, Button, Cursor, Interaction};
use iced::widget::canvas::Action;
use iced::{Event, Point, Rectangle, Size, window};
use visual::semantic::{Grip, PartId, WidgetGesture};

/// How far, in the panel, a press goes before it is a drag.
const SLACK: f32 = 3.0;
/// The side of a resize handle in the panel.
pub(super) const HANDLE: f32 = 8.0;

#[derive(Default)]
pub(super) struct Hand {
    pub drag: Option<Drag>,
    /// Whether the arrow keys are for the picture.
    focused: bool,
    /// Where the pointer was last seen.
    pub at: Option<Point>,
}

#[derive(Clone, Copy)]
pub(super) struct Drag {
    pub node: PartId,
    pub grip: Option<Grip>,
    from: Point,
    pub moved: bool,
    /// Chosen if let go without a drag.
    pending: Option<PartId>,
}

fn arrange(gesture: WidgetGesture) -> Message {
    say(WidgetMsg::Arrange(gesture))
}

fn uncarry() -> Action<Message> {
    Action::publish(Message::Designer(Msg::Uncarry))
}

/// Where the handles of a control stand: a control too small for them has them around it,
/// or they would cover all of it and no press could move it.
fn around(bounds: Rectangle) -> Rectangle {
    let least = HANDLE * 3.0;
    let across = (least - bounds.width).max(0.0);
    let down = (least - bounds.height).max(0.0);
    Rectangle {
        x: bounds.x - across / 2.0,
        y: bounds.y - down / 2.0,
        width: bounds.width + across,
        height: bounds.height + down,
    }
}

/// The cursor of a handle.
fn resizing(grip: Grip) -> Interaction {
    let across = grip.left || grip.right;
    let down = grip.top || grip.bottom;
    match (across, down) {
        (true, false) => Interaction::ResizingHorizontally,
        (false, _) => Interaction::ResizingVertically,
        _ if grip.left == grip.top => Interaction::ResizingDiagonallyDown,
        _ => Interaction::ResizingDiagonallyUp,
    }
}

impl Picture<'_> {
    /// The handles of the chosen control, where they are in the panel.
    pub(super) fn handles(&self, mapping: Mapping) -> Vec<(Grip, Rectangle)> {
        let Some(area) = self.places.areas.get(&self.chosen) else {
            return Vec::new();
        };
        if self.places.unseen.contains(&self.chosen) || !self.arranges {
            return Vec::new();
        }
        let bounds = around(mapping.panel(super::picture::rect(*area)));
        let contained = self.widget.container_of(self.chosen).is_some();
        let across = [bounds.x, bounds.center_x(), bounds.x + bounds.width];
        let down = [bounds.y, bounds.center_y(), bounds.y + bounds.height];
        let mut found = Vec::new();
        for (row, y) in down.into_iter().enumerate() {
            for (column, x) in across.into_iter().enumerate() {
                let grip = Grip {
                    left: column == 0,
                    top: row == 0,
                    right: column == 2,
                    bottom: row == 2,
                };
                // A container leaves only the right and bottom sides to drag.
                let fixed = contained && (grip.left || grip.top);
                if (row == 1 && column == 1) || fixed {
                    continue;
                }
                let corner = Point::new(x - HANDLE / 2.0, y - HANDLE / 2.0);
                found.push((grip, Rectangle::new(corner, Size::new(HANDLE, HANDLE))));
            }
        }
        found
    }

    fn handle_at(&self, at: Point, room: Size) -> Option<Grip> {
        let handles = self.handles(Mapping::new(self.screen, room));
        let found = handles.into_iter().find(|(_, held)| held.contains(at));
        found.map(|(grip, _)| grip)
    }

    /// The control a press at `at` drags, and the one it chooses if it is not dragged.
    fn pressed(&self, at: Point, room: Size) -> Option<(PartId, Option<PartId>)> {
        let top = self.under(at, room);
        let root = self.widget.nodes.first().map(|node| node.id);
        let mapping = Mapping::new(self.screen, room);
        let point = mapping.canvas(at);
        let area = self.places.areas.get(&self.chosen);
        // One too small to be hit is also held by the room its handles stand around,
        // even where no control is under the pointer.
        let slight = area.is_some_and(|area| {
            let bounds = mapping.panel(super::picture::rect(*area));
            (bounds.width < HANDLE || bounds.height < HANDLE) && around(bounds).contains(at)
        });
        let other = top != Some(self.chosen);
        if slight && other && Some(self.chosen) != root {
            return Some((self.chosen, top));
        }
        let top = top?;
        let inside = area.is_some_and(|area| area.holds(point));
        let held = Some(self.chosen) != root
            && top != self.chosen
            && inside
            && self.widget.within(top, self.chosen);
        Some(if held {
            (self.chosen, Some(top))
        } else {
            (top, None)
        })
    }

    /// What `drag` let go at `at` did; `bounds` is where the picture is.
    pub(super) fn gesture(&self, drag: Drag, bounds: Rectangle, at: Point) -> WidgetGesture {
        let mapping = Mapping::new(self.screen, bounds.size());
        let local = |point: Point| Point::new(point.x - bounds.x, point.y - bounds.y);
        let pointer = mapping.canvas(local(at));
        let [from_x, from_y] = mapping.canvas(local(drag.from));
        let [x, y] = pointer;
        let by = [x - from_x, y - from_y];
        let node = drag.node;
        match drag.grip {
            Some(grip) => WidgetGesture::Resize { node, grip, by },
            None => WidgetGesture::Move { node, by, pointer },
        }
    }

    pub(super) fn handle(
        &self,
        hand: &mut Hand,
        event: &Event,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> Option<Action<Message>> {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(Button::Left)) => {
                self.press(hand, bounds, cursor)
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                hand.at = Some(*position);
                if let Some(drag) = &mut hand.drag {
                    drag.moved |= drag.from.distance(*position) > SLACK;
                    return Some(Action::request_redraw().and_capture());
                }
                self.carried.map(|_| Action::request_redraw())
            }
            Event::Mouse(mouse::Event::ButtonReleased(Button::Left)) => {
                self.release(hand, bounds, cursor)
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                self.key(hand, key, *modifiers)
            }
            Event::Window(window::Event::Unfocused) => {
                let dragged = hand.drag.take().is_some();
                if self.carried.is_some() {
                    return Some(uncarry());
                }
                dragged.then(Action::request_redraw)
            }
            _ => None,
        }
    }

    fn press(&self, hand: &mut Hand, bounds: Rectangle, cursor: Cursor) -> Option<Action<Message>> {
        let local = cursor.position_in(bounds);
        hand.focused = local.is_some();
        let (local, from) = local.zip(cursor.position())?;
        // A class still held here lost its release.
        if self.carried.is_some() {
            return Some(uncarry().and_capture());
        }
        let drag = |node, grip, pending| Drag {
            node,
            grip,
            from,
            moved: false,
            pending,
        };
        if let Some(grip) = self.handle_at(local, bounds.size()) {
            hand.drag = Some(drag(self.chosen, Some(grip), None));
            return Some(Action::request_redraw().and_capture());
        }
        let (node, pending) = self.pressed(local, bounds.size())?;
        hand.drag = Some(drag(node, None, pending));
        let action = match pending {
            Some(_) => Action::request_redraw(),
            None => Action::publish(say(WidgetMsg::Open(node))),
        };
        Some(action.and_capture())
    }

    fn release(
        &self,
        hand: &mut Hand,
        bounds: Rectangle,
        cursor: Cursor,
    ) -> Option<Action<Message>> {
        let at = cursor.position().or(hand.at);
        if let Some(drag) = hand.drag.take() {
            let done = match at {
                Some(at) if drag.moved => Some(arrange(self.gesture(drag, bounds, at))),
                _ => drag.pending.map(|node| say(WidgetMsg::Open(node))),
            };
            let action = match done {
                Some(message) => Action::publish(message),
                None => Action::request_redraw(),
            };
            return Some(action.and_capture());
        }
        let class = self.carried?;
        let mapping = Mapping::new(self.screen, bounds.size());
        let inside = cursor.position_in(bounds);
        let inside = inside.filter(|at| mapping.window().contains(*at));
        let Some(at) = inside else {
            return Some(uncarry());
        };
        let pointer = mapping.canvas(at);
        let dropped = arrange(WidgetGesture::Add { class, pointer });
        Some(Action::publish(dropped).and_capture())
    }

    fn key(
        &self,
        hand: &mut Hand,
        key: &Key,
        modifiers: keyboard::Modifiers,
    ) -> Option<Action<Message>> {
        // The steps of a nudge in the graph.
        let step = if self.snap { GRID } else { 4.0 };
        let by = match key {
            Key::Named(Named::Escape) => {
                let dragged = hand.drag.take().is_some();
                if self.carried.is_some() {
                    return Some(uncarry().and_capture());
                }
                return dragged.then(|| Action::request_redraw().and_capture());
            }
            Key::Named(Named::ArrowLeft) => [-step, 0.0],
            Key::Named(Named::ArrowRight) => [step, 0.0],
            Key::Named(Named::ArrowUp) => [0.0, -step],
            Key::Named(Named::ArrowDown) => [0.0, step],
            // The keyboard goes elsewhere.
            Key::Named(Named::Tab | Named::PageUp | Named::PageDown) => {
                hand.focused = false;
                hand.drag = None;
                return None;
            }
            Key::Character(held) => {
                let history = matches!(held.as_str(), "z" | "y" | "s" | "Z" | "Y" | "S");
                if modifiers.command() && !history {
                    hand.focused = false;
                }
                return None;
            }
            _ => return None,
        };
        let free = hand.drag.is_none() && self.carried.is_none();
        let plain = !modifiers.command() && !modifiers.alt() && !modifiers.shift();
        if !(hand.focused && self.keys && free && plain) {
            return None;
        }
        let node = self.chosen;
        let nudge = arrange(WidgetGesture::Nudge { node, by });
        Some(Action::publish(nudge).and_capture())
    }

    pub(super) fn pointer(&self, hand: &Hand, bounds: Rectangle, cursor: Cursor) -> Interaction {
        if let Some(drag) = hand.drag.filter(|drag| drag.moved) {
            return drag.grip.map_or(Interaction::Grabbing, resizing);
        }
        if self.carried.is_some() {
            return Interaction::Grabbing;
        }
        let Some(at) = cursor.position_in(bounds) else {
            return Interaction::default();
        };
        if let Some(grip) = self.handle_at(at, bounds.size()) {
            return resizing(grip);
        }
        match self.under(at, bounds.size()) {
            Some(node) if node == self.chosen => Interaction::Grab,
            Some(_) => Interaction::Pointer,
            None => Interaction::default(),
        }
    }
}

#[cfg(test)]
mod tests;
