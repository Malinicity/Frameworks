//! The canvas follows a drag that is held at its edge (canon UX-N03).

use super::{Gesture, Interaction};
use iced::advanced::Shell;
use iced::{Point, Rectangle, Size, Vector, mouse};
use std::time::Instant;

use crate::studio::Message;

/// How near the edge the pointer starts to bring the canvas.
const ZONE: f32 = 30.0;
/// The canvas units of screen a second moved by a pointer at the edge itself
/// or past it.
const SPEED: f32 = 900.0;
/// The longest step one frame may stand for.
const FRAME: f32 = 0.05;

/// Where the canvas goes, a second, for a pointer at `pointer` in a canvas of
/// `size`.
fn pull(pointer: Point, size: Size) -> Vector {
    let along = |at: f32, length: f32| {
        let near = (ZONE - at).clamp(0.0, ZONE);
        let far = (at - (length - ZONE)).clamp(0.0, ZONE);
        (near - far) / ZONE * SPEED
    };
    Vector::new(along(pointer.x, size.width), along(pointer.y, size.height))
}

impl Interaction {
    /// Move the canvas for one frame of a drag, and ask for the next frame
    /// while the pointer stays at the edge.
    pub(super) fn follow(
        &mut self,
        now: Instant,
        bounds: Rectangle,
        cursor: mouse::Cursor,
        shell: &mut Shell<'_, Message>,
    ) {
        let dragging = self
            .active
            .is_some_and(|gesture| !matches!(gesture, Gesture::Pan { .. }));
        let pull = cursor
            .position()
            .filter(|_| dragging)
            .map(|pointer| pointer - Vector::new(bounds.x, bounds.y))
            .map(|pointer| pull(pointer, bounds.size()))
            .filter(|pull| *pull != Vector::ZERO);
        let Some(pull) = pull else {
            self.followed = None;
            return;
        };
        if let Some(last) = self.followed.replace(now) {
            let step = now.saturating_duration_since(last).as_secs_f32().min(FRAME);
            self.offset += pull * step;
        }
        shell.request_redraw();
    }
}
