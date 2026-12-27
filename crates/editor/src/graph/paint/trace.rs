//! Emphasis over connections: what the pointer is on, and what a wire being
//! dragged would replace.

use super::{GraphView, quad};
use crate::graph::geometry::{NodeHit, hit_node};
use crate::graph::gesture::{Gesture, Interaction};
use crate::graph::shapes::WireShape;
use crate::theme;
use iced::advanced::Renderer as _;
use iced::advanced::text::{self, Paragraph as _, Renderer as _};
use iced::{Color, Font, Point, Rectangle, Renderer, Size, Transformation, Vector};
use visual::graph::{Endpoint, Link};

const SAMPLES: u8 = 40;
const DOT: f32 = 3.5;
const LABEL_SIZE: f32 = 11.0;
const WRAP: f32 = 420.0;

type Paragraph = <Renderer as text::Renderer>::Paragraph;

fn stroke(renderer: &mut Renderer, view: &GraphView<'_>, link: Link, color: Color) {
    let Ok((shape, _, _)) = WireShape::resolve(view.graph, link) else {
        return;
    };
    for step in 0..=SAMPLES {
        let at = shape.at(f32::from(step) / f32::from(SAMPLES));
        let bounds = Rectangle {
            x: at.x - DOT * 0.5,
            y: at.y - DOT * 0.5,
            width: DOT,
            height: DOT,
        };
        quad(renderer, bounds, color, None);
    }
}

/// A label shaped once, where its text becomes known, and painted by
/// reference on every frame it is shown.
pub(in crate::graph) struct Caption {
    paragraph: Paragraph,
    #[cfg(test)]
    label: String,
}

impl Caption {
    pub(in crate::graph) fn new(label: String) -> Self {
        Self::shaped(label, f32::INFINITY, text::Wrapping::None)
    }

    /// A label of whole messages, which takes as many lines as it needs.
    pub(in crate::graph) fn wrapped(label: String) -> Self {
        Self::shaped(label, WRAP, text::Wrapping::Word)
    }

    fn shaped(label: String, width: f32, wrapping: text::Wrapping) -> Self {
        let paragraph = Paragraph::with_text(text::Text {
            content: label.as_str(),
            bounds: Size::new(width, f32::INFINITY),
            size: LABEL_SIZE.into(),
            line_height: text::LineHeight::default(),
            font: Font::default(),
            align_x: text::Alignment::Left,
            align_y: iced::alignment::Vertical::Top,
            shaping: text::Shaping::Basic,
            wrapping,
        });
        Self {
            paragraph,
            #[cfg(test)]
            label,
        }
    }

    #[cfg(test)]
    pub(in crate::graph) fn label(&self) -> &str {
        &self.label
    }

    pub(super) fn size(&self) -> Size {
        self.paragraph.min_bounds()
    }

    /// In `ink`, in the middle of `bounds`.
    pub(super) fn center(&self, renderer: &mut Renderer, bounds: Rectangle, ink: Color) {
        let text = self.paragraph.min_bounds();
        let at = Point::new(
            bounds.center_x() - text.width * 0.5,
            bounds.center_y() - text.height * 0.5,
        );
        renderer.fill_paragraph(&self.paragraph, at, ink, bounds);
    }

    /// Drawn beside `point` at the same size on screen whatever the zoom, within
    /// a view of `room`.
    pub(super) fn draw(
        &self,
        renderer: &mut Renderer,
        camera: &Interaction,
        point: Point,
        room: Size,
    ) {
        let text = self.paragraph.min_bounds();
        let size = Size::new(
            text.width + 1.2 * LABEL_SIZE,
            text.height + 0.6 * LABEL_SIZE,
        );
        let at = Point::new(
            point.x * camera.zoom + camera.offset.x,
            point.y * camera.zoom + camera.offset.y,
        );
        let place = beside(at, size, room);
        let bounds = Rectangle::new(Point::ORIGIN + place, size);
        let inset = Point::new(
            bounds.x + 0.6 * LABEL_SIZE,
            bounds.center_y() - text.height * 0.5,
        );
        renderer.with_translation(point - Point::ORIGIN, |renderer| {
            let scale = Transformation::scale(1.0 / camera.zoom);
            renderer.with_transformation(scale, |renderer| {
                quad(
                    renderer,
                    bounds,
                    theme::colors().dock,
                    Some(theme::colors().accent),
                );
                renderer.fill_paragraph(&self.paragraph, inset, theme::colors().text, bounds);
            });
        });
    }
}

/// Where a label of `size` goes from the pointer at `at`, inside a view of
/// `room`: past it, moved left when the right edge would cut it, and above it
/// when the bottom would.
pub(super) fn beside(at: Point, size: Size, room: Size) -> Vector {
    let x = 14.0_f32.min(room.width - at.x - size.width);
    let below = 18.0;
    let y = if at.y + below + size.height > room.height {
        -(size.height + 8.0)
    } else {
        below
    };
    Vector::new(x.max(-at.x), y.max(-at.y))
}

/// The connection that would go away if the wire being dragged from
/// `endpoint` were released at `point`.
fn replaced(
    view: &GraphView<'_>,
    camera: &Interaction,
    endpoint: Endpoint,
    output: bool,
    point: Point,
) -> Option<Link> {
    let NodeHit::Pin(other, direction) = hit_node(view.graph, point, 10.0 / camera.zoom)? else {
        return None;
    };
    if direction == output {
        return None;
    }
    let (from, to) = if output {
        (endpoint, other)
    } else {
        (other, endpoint)
    };
    view.graph.replaced_by(from, to)
}

/// Trace what the pointer is over, and give the label to show beside it, which
/// goes over everything.
pub(super) fn draw<'a>(
    renderer: &mut Renderer,
    view: &GraphView<'_>,
    camera: &'a Interaction,
    point: Point,
    replacing: &'a Caption,
) -> Option<&'a Caption> {
    match camera.active {
        Some(Gesture::Link {
            endpoint, output, ..
        }) => {
            let link = replaced(view, camera, endpoint, output, point)?;
            stroke(renderer, view, link, theme::colors().red);
            Some(replacing)
        }
        Some(_) => None,
        None => {
            let hover = camera.hover.as_ref();
            let hover = hover.filter(|hover| hover.current(view.revision))?;
            for link in view.graph.edges().filter(|link| hover.traces(link)) {
                stroke(renderer, view, link, theme::colors().accent);
            }
            Some(hover.caption())
        }
    }
}
