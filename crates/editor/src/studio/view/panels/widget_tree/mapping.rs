//! The one mapping between the panel the picture is drawn in and the widget's own coordinates.
//!
//! Three spaces, from the widget outwards:
//! - canvas: where Godot anchors the controls; every rectangle of a picture is in it, and so
//!   are anchors and offsets;
//! - window: `canvas * stretch scale + stretch offset`, as the stretch of the project says;
//! - panel: `window * fit + origin`, the window shrunk or grown to the room there is.

use builder::{Screen, ViewRect};
use iced::{Point, Rectangle, Size};

/// The room left around the window.
const MARGIN: f32 = 8.0;

#[derive(Clone, Copy)]
pub(super) struct Mapping {
    screen: Screen,
    /// Window to panel.
    fit: f32,
    origin: Point,
}

impl Mapping {
    /// The window of `screen`, as large as fits whole in `room` and in its middle.
    pub(super) fn new(screen: Screen, room: Size) -> Self {
        let width = screen.window.width as f32;
        let height = screen.window.height as f32;
        let inside = |side: f32| (side - 2.0 * MARGIN).max(1.0);
        let fit = (inside(room.width) / width).min(inside(room.height) / height);
        let origin = Point::new(
            (room.width - width * fit) / 2.0,
            (room.height - height * fit) / 2.0,
        );
        Self {
            screen,
            fit,
            origin,
        }
    }

    /// Where the window is in the panel.
    pub(super) fn window(self) -> Rectangle {
        let window = self.screen.window;
        let size = Size::new(window.width as f32, window.height as f32);
        Rectangle::new(self.origin, size * self.fit)
    }

    /// Panel units for one canvas unit, across and down.
    pub(super) fn scale(self) -> [f32; 2] {
        self.screen.scale.map(|held| held as f32 * self.fit)
    }

    /// Where a point of the canvas is in the panel.
    fn place(self, x: f64, y: f64) -> Point {
        let [across, down] = self.scale();
        let [left, top] = self.screen.offset.map(|held| held as f32 * self.fit);
        Point::new(
            self.origin.x + left + x as f32 * across,
            self.origin.y + top + y as f32 * down,
        )
    }

    /// Where a rectangle of the canvas is in the panel.
    pub(super) fn panel(self, held: ViewRect) -> Rectangle {
        let [across, down] = self.scale();
        let size = Size::new(held.width as f32 * across, held.height as f32 * down);
        Rectangle::new(self.place(held.x, held.y), size)
    }

    /// The whole canvas.
    pub(super) fn whole(self) -> Rectangle {
        let [width, height] = self.screen.canvas;
        self.panel(ViewRect {
            x: 0.0,
            y: 0.0,
            width,
            height,
        })
    }

    /// The point of the canvas under a point of the panel.
    pub(super) fn canvas(self, at: Point) -> [f64; 2] {
        let zero = self.place(0.0, 0.0);
        let [across, down] = self.scale();
        [
            f64::from((at.x - zero.x) / across),
            f64::from((at.y - zero.y) / down),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::{Mapping, Screen, ViewRect};
    use builder::ViewSize;
    use iced::{Point, Size};

    #[test]
    fn a_canvas_point_goes_through_the_stretch_and_the_fit_and_back() {
        let window = ViewSize {
            width: 1920,
            height: 1200,
        };
        let screen = Screen {
            canvas: [1152.0, 648.0],
            scale: [2.0, 2.0],
            offset: [0.0, 60.0],
            ..Screen::plain(window)
        };
        // Half the window, eight pixels in.
        let mapping = Mapping::new(screen, Size::new(976.0, 616.0));
        let held = mapping.panel(ViewRect {
            x: 10.0,
            y: 20.0,
            width: 30.0,
            height: 40.0,
        });
        assert_eq!((held.x, held.y), (18.0, 58.0));
        assert_eq!((held.width, held.height), (30.0, 40.0));
        assert_eq!(mapping.canvas(Point::new(18.0, 58.0)), [10.0, 20.0]);
        assert_eq!(mapping.window().width, 960.0);
    }
}
