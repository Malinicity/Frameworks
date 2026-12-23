use super::{Edge, Msg, Sizes};
use crate::studio::{Message, Studio};
use iced::{Point, Size};
use visual::graph::GraphError;

fn send(studio: &mut Studio, message: Msg) {
    drop(studio.update(Message::Resize(message)));
}

fn sizes(sizes: &Sizes) -> [f32; 3] {
    [
        sizes.of(Edge::Left, 258),
        sizes.of(Edge::Right, 310),
        sizes.of(Edge::Bottom, 250),
    ]
}

#[test]
fn a_held_separator_follows_the_pointer_within_its_bounds() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    send(&mut studio, Msg::Window(Size::new(1200.0, 800.0)));
    // Nothing is in hand yet.
    send(&mut studio, Msg::Drag(Point::new(300.0, 300.0)));
    assert_eq!(sizes(&studio.sizes), [258.0, 310.0, 250.0]);

    send(&mut studio, Msg::Press(Edge::Left));
    for (x, width) in [(302.5, 300.0), (0.0, 155.0), (1100.0, 432.0)] {
        send(&mut studio, Msg::Drag(Point::new(x, 300.0)));
        assert_eq!(studio.sizes.of(Edge::Left, 258), width);
    }
    send(&mut studio, Msg::Release);
    send(&mut studio, Msg::Drag(Point::new(202.5, 300.0)));
    assert_eq!(studio.sizes.of(Edge::Left, 258), 432.0);

    send(&mut studio, Msg::Press(Edge::Right));
    for (x, width) in [(897.5, 300.0), (1200.0, 155.0), (0.0, 432.0)] {
        send(&mut studio, Msg::Drag(Point::new(x, 300.0)));
        assert_eq!(studio.sizes.of(Edge::Right, 310), width);
    }
    send(&mut studio, Msg::Release);

    send(&mut studio, Msg::Press(Edge::Bottom));
    for (y, height) in [(469.5, 300.0), (799.0, 90.0), (0.0, 520.0)] {
        send(&mut studio, Msg::Drag(Point::new(600.0, y)));
        assert_eq!(studio.sizes.of(Edge::Bottom, 250), height);
    }
    send(&mut studio, Msg::Release);

    // A smaller window takes the chosen sizes down, and a wide one stops at 500.
    send(&mut studio, Msg::Window(Size::new(1000.0, 600.0)));
    assert_eq!(sizes(&studio.sizes), [360.0, 360.0, 390.0]);
    send(&mut studio, Msg::Window(Size::new(3000.0, 1600.0)));
    send(&mut studio, Msg::Press(Edge::Left));
    send(&mut studio, Msg::Drag(Point::new(2000.0, 300.0)));
    assert_eq!(studio.sizes.of(Edge::Left, 258), 500.0);

    drop(studio.update(Message::ResetWorkspace));
    assert_eq!(sizes(&studio.sizes), [258.0, 310.0, 250.0]);
    Ok(())
}
