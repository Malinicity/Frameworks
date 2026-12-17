//! Emphasis over connections: what the pointer is on, and what a wire being
//! dragged would replace.

use super::{GraphView, quad};
use crate::graph::geometry::{NodeHit, hit_node};
use crate::graph::gesture::{Gesture, Interaction};
use crate::graph::shapes::WireShape;
use crate::theme;
use iced::advanced::Renderer as _;
use iced::advanced::text::{self, Paragraph as _, Renderer as _};
use iced::{Color, Font, Point, Rectangle, Renderer, Size, Transformation};
use visual::graph::{Endpoint, Link};

const SAMPLES: u8 = 40;
const DOT: f32 = 3.5;
const LABEL_SIZE: f32 = 11.0;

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
        let paragraph = Paragraph::with_text(text::Text {
            content: label.as_str(),
            bounds: Size::new(f32::INFINITY, f32::INFINITY),
            size: LABEL_SIZE.into(),
            line_height: text::LineHeight::default(),
            font: Font::default(),
            align_x: text::Alignment::Left,
            align_y: iced::alignment::Vertical::Top,
            shaping: text::Shaping::Basic,
            wrapping: text::Wrapping::None,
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

    /// Drawn beside `point` at the same size on screen whatever the zoom.
    fn draw(&self, renderer: &mut Renderer, camera: &Interaction, point: Point) {
        let text = self.paragraph.min_bounds();
        let bounds = Rectangle {
            x: 14.0,
            y: 18.0,
            width: text.width + 1.2 * LABEL_SIZE,
            height: LABEL_SIZE * 1.9,
        };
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
                renderer.fill_paragraph(&self.paragraph, inset, Color::WHITE, bounds);
            });
        });
    }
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

pub(super) fn draw(
    renderer: &mut Renderer,
    view: &GraphView<'_>,
    camera: &Interaction,
    point: Point,
    replacing: &Caption,
) {
    match camera.active {
        Some(Gesture::Link {
            endpoint, output, ..
        }) => {
            if let Some(link) = replaced(view, camera, endpoint, output, point) {
                stroke(renderer, view, link, theme::colors().red);
                replacing.draw(renderer, camera, point);
            }
        }
        Some(_) => {}
        None => {
            let hover = camera.hover.as_ref();
            let Some(hover) = hover.filter(|hover| hover.current(view.revision)) else {
                return;
            };
            for link in view.graph.edges().filter(|link| hover.traces(link)) {
                stroke(renderer, view, link, theme::colors().accent);
            }
            hover.caption().draw(renderer, camera, point);
        }
    }
}
