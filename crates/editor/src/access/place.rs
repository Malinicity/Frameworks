//! Where the window is on the screen, so that the provider can answer with
//! screen positions.
//!
//! X11 tells a window where it is and Wayland does not: there nothing is told.
//! The position known is that of the window's frame, so screen positions are
//! off by the thickness of its title bar and border.

use super::Signal;
use crate::studio::Message;
use accesskit::Rect;
use iced::{Event, Point, Size, Task, event, window};

/// Events after which the window is elsewhere or covers another area. They are
/// followed even before a client asks for the tree, which is answered with the
/// last bounds told. The bridge only places a window it already answers for.
pub fn placed(event: Event, _: event::Status, id: window::Id) -> Option<Message> {
    match event {
        Event::Window(
            window::Event::Moved(_) | window::Event::Resized(_) | window::Event::Rescaled(_),
        ) => Some(Message::Access(Signal::Placed(id))),
        _ => None,
    }
}

/// The window's area in physical pixels, from the logical units iced reports.
/// There is none when the platform gives no position.
fn bounds(position: Option<Point>, size: Size, scale: f32) -> Option<Rect> {
    let position = position?;
    let physical = |logical: f32| (f64::from(logical) * f64::from(scale)).round();
    let (x, y) = (physical(position.x), physical(position.y));
    Some(Rect {
        x0: x,
        y0: y,
        x1: x + physical(size.width),
        y1: y + physical(size.height),
    })
}

/// Tells the provider where the window is now.
pub fn place(id: window::Id) -> Task<()> {
    window::position(id).then(move |position| {
        window::size(id).then(move |size| {
            window::scale_factor(id).then(move |scale| match bounds(position, size, scale) {
                Some(area) => window::run(id, move |_| super::platform::place(area)),
                None => Task::none(),
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounds_are_physical_screen_pixels() {
        let area = bounds(Some(Point::new(-80.0, 40.0)), Size::new(800.0, 600.0), 1.25);
        assert_eq!(area, Some(Rect::new(-100.0, 50.0, 900.0, 800.0)));
    }

    #[test]
    fn no_position_gives_no_bounds() {
        assert_eq!(bounds(None, Size::new(800.0, 600.0), 1.0), None);
    }

    #[test]
    fn moving_resizing_and_rescaling_place_the_window() {
        let id = window::Id::unique();
        for change in [
            window::Event::Moved(Point::new(1.0, 2.0)),
            window::Event::Resized(Size::new(3.0, 4.0)),
            window::Event::Rescaled(2.0),
        ] {
            let message = placed(Event::Window(change), event::Status::Ignored, id);
            assert!(matches!(
                message,
                Some(Message::Access(Signal::Placed(placed))) if placed == id
            ));
        }
        let other = Event::Window(window::Event::Focused);
        assert!(placed(other, event::Status::Ignored, id).is_none());
    }
}
