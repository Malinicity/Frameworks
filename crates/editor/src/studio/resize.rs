//! The separators of the workspace, dragged to size the panels around the
//! graph. The sizes belong to the window, like which panels are shown, and are
//! not kept for the next start.

use super::view::FOOT_HEIGHT;
use super::{Message, Studio};
use iced::widget::{container, mouse_area, space};
use iced::{Element, Event, Point, Size, Subscription, Task, event, mouse, touch, window};

/// How wide a separator is.
const THICKNESS: u32 = 5;
const SIDE_MIN: f32 = 155.0;
const SIDE_MAX: f32 = 500.0;
/// The share of the window a side panel may take.
const SIDE_SHARE: f32 = 0.36;
const BOTTOM_MIN: f32 = 90.0;
const BOTTOM_SHARE: f32 = 0.65;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Edge {
    Left,
    Right,
    Bottom,
}

#[derive(Clone, Copy, Debug)]
pub enum Msg {
    Window(Size),
    Press(Edge),
    /// Where the pointer is in the window while a separator is held.
    Drag(Point),
    Release,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Sizes {
    window: Size,
    held: Option<Edge>,
    /// What the user chose. A panel that was not dragged has its own size.
    left: Option<f32>,
    right: Option<f32>,
    bottom: Option<f32>,
}

impl Default for Sizes {
    fn default() -> Self {
        Self {
            // What the window is opened with, until it says otherwise.
            window: Size::new(1648.0, 928.0),
            held: None,
            left: None,
            right: None,
            bottom: None,
        }
    }
}

impl Sizes {
    pub(super) const fn window_height(&self) -> f32 {
        self.window.height
    }

    /// The size of the panel at `edge`, which is `fallback` until it is chosen.
    /// A window made smaller takes a chosen size down with it.
    pub(super) fn of(&self, edge: Edge, fallback: u32) -> f32 {
        let chosen = match edge {
            Edge::Left => self.left,
            Edge::Right => self.right,
            Edge::Bottom => self.bottom,
        };
        chosen.map_or(fallback as f32, |size| self.clamped(edge, size))
    }

    fn clamped(&self, edge: Edge, size: f32) -> f32 {
        let (min, max) = match edge {
            Edge::Left | Edge::Right => (
                SIDE_MIN,
                SIDE_MAX.min((self.window.width * SIDE_SHARE).floor()),
            ),
            Edge::Bottom => (BOTTOM_MIN, (self.window.height * BOTTOM_SHARE).floor()),
        };
        // Not `clamp`: in a very small window the maximum is under the minimum.
        size.min(max).max(min)
    }

    pub(super) fn update(&mut self, message: Msg) {
        match message {
            Msg::Window(size) => self.window = size,
            Msg::Press(edge) => self.held = Some(edge),
            Msg::Drag(point) => self.drag(point),
            Msg::Release => self.held = None,
        }
    }

    /// Put the middle of the separator in hand under the pointer.
    fn drag(&mut self, point: Point) {
        let Some(edge) = self.held else {
            return;
        };
        let half = THICKNESS as f32 / 2.0;
        let size = match edge {
            Edge::Left => point.x - half,
            Edge::Right => self.window.width - point.x - half,
            Edge::Bottom => self.window.height - FOOT_HEIGHT as f32 - point.y - half,
        };
        let size = Some(self.clamped(edge, size));
        match edge {
            Edge::Left => self.left = size,
            Edge::Right => self.right = size,
            Edge::Bottom => self.bottom = size,
        }
    }

    /// Back to the sizes the panels have on their own.
    pub(super) fn reset(&mut self) {
        (self.left, self.right, self.bottom) = (None, None, None);
    }

    /// The pointer is only followed while a separator is held.
    pub(super) fn subscription(&self) -> Subscription<Message> {
        let drag = match self.held {
            Some(_) => event::listen_with(dragged),
            None => Subscription::none(),
        };
        Subscription::batch([event::listen_with(resized), drag])
    }
}

fn resized(event: Event, _status: event::Status, _window: window::Id) -> Option<Message> {
    match event {
        Event::Window(window::Event::Opened { size, .. } | window::Event::Resized(size)) => {
            Some(Message::Resize(Msg::Window(size)))
        }
        _ => None,
    }
}

/// The release counts wherever it happens, on the separator or not.
fn dragged(event: Event, _status: event::Status, _window: window::Id) -> Option<Message> {
    let message = match event {
        Event::Mouse(mouse::Event::CursorMoved { position })
        | Event::Touch(touch::Event::FingerMoved { position, .. }) => Msg::Drag(position),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
        | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. })
        | Event::Window(window::Event::Unfocused) => Msg::Release,
        _ => return None,
    };
    Some(Message::Resize(message))
}

impl Studio {
    /// Sizing a panel changes no document, so nothing holds it back.
    pub(super) fn resize(&mut self, message: Msg) -> Task<Message> {
        self.sizes.update(message);
        Task::none()
    }

    /// The separator at `edge`, to be taken hold of.
    pub(super) fn separator(
        &self,
        edge: Edge,
        style: fn(&iced::Theme) -> container::Style,
    ) -> Element<'_, Message> {
        let (bar, pointer) = match edge {
            Edge::Left | Edge::Right => (
                container(space::vertical()).width(THICKNESS),
                mouse::Interaction::ResizingHorizontally,
            ),
            Edge::Bottom => (
                container(space::horizontal()).height(THICKNESS),
                mouse::Interaction::ResizingVertically,
            ),
        };
        mouse_area(bar.style(style))
            .on_press(Message::Resize(Msg::Press(edge)))
            // A click may be over before the pointer is followed.
            .on_release(Message::Resize(Msg::Release))
            .interaction(pointer)
            .into()
    }
}

#[cfg(test)]
mod tests;
