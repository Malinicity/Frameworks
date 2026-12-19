//! A graph that is only looked at, and the zoom it shares with one that is
//! edited.

use super::{Gesture, Interaction};
use crate::studio::Message;
use iced::advanced::Shell;
use iced::{Event, Point, Rectangle, Vector, mouse};

impl Interaction {
    /// Zoom about the place under the pointer, which stays there.
    pub(super) fn zoom_at(&mut self, screen: Point, fixed: Point, delta: mouse::ScrollDelta) {
        let amount = match delta {
            mouse::ScrollDelta::Lines { y, .. } => y,
            mouse::ScrollDelta::Pixels { y, .. } => y / 40.0,
        };
        if amount.is_finite() {
            self.zoom = (self.zoom * 1.15_f32.powf(amount)).clamp(0.2, 2.5);
            self.offset = Vector::new(
                screen.x - fixed.x * self.zoom,
                screen.y - fixed.y * self.zoom,
            );
        }
    }

    /// Pan with any button and zoom with the wheel. Nothing is published.
    pub(super) fn look(
        &mut self,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        shell: &mut Shell<'_, Message>,
    ) {
        let screen = cursor.position_in(bounds);
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(button)) => {
                let Some(start) = screen else {
                    return;
                };
                self.active = Some(Gesture::Pan {
                    button: *button,
                    start,
                    origin: self.offset,
                });
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => {
                let (Some(Gesture::Pan { start, origin, .. }), Some(at)) = (self.active, screen)
                else {
                    return;
                };
                self.offset = origin + (at - start);
            }
            Event::Mouse(mouse::Event::ButtonReleased(_)) => {
                if self.active.take().is_none() {
                    return;
                }
            }
            Event::Mouse(mouse::Event::WheelScrolled { delta }) => {
                let Some(screen) = screen else {
                    return;
                };
                self.zoom_at(screen, self.world(screen), *delta);
            }
            _ => return,
        }
        shell.capture_event();
        shell.request_redraw();
    }
}
