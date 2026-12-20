use super::{GraphView, order::DrawOrder, quad};
use crate::graph::frames::{drag_frame, frame_bounds};
use crate::graph::geometry::{
    Minimap, anchor, bounds as node_bounds, flag_band, flag_mark, origin,
};
use crate::graph::gesture::{Gesture, Interaction, drag_position, marquee};
use crate::graph::paint::trace::Caption;
use crate::theme;
use builder::Level;
use iced::advanced::Renderer as _;
use iced::advanced::renderer::Quad;

use iced::{Border, Color, Point, Rectangle, Renderer};

pub(super) fn minimap(
    renderer: &mut Renderer,
    view: &GraphView<'_>,
    order: &DrawOrder,
    bounds: Rectangle,
    visible: Rectangle,
) {
    if !view.minimap {
        return;
    }
    let Some(map) = Minimap::new(view.graph, bounds) else {
        return;
    };
    // The background owns a layer, so it covers node meshes and text below.
    renderer.with_layer(map.rect, |renderer| {
        mini_quad(
            renderer,
            map.rect,
            theme::colors().dock,
            Some(Color::from_rgb8(109, 101, 88)),
            1.0,
            5.0,
        );
        for node in order.nodes(view.graph) {
            mini_quad(
                renderer,
                map.project(node_bounds(node)),
                crate::graph::shapes::header_color(node.kind()),
                Some(Color::from_rgb8(119, 119, 119)),
                0.4,
                1.0,
            );
        }
        mini_quad(
            renderer,
            map.project(visible),
            Color::TRANSPARENT,
            Some(theme::colors().accent),
            0.8,
            0.0,
        );
    });
}

pub(super) fn mini_quad(
    renderer: &mut Renderer,
    bounds: Rectangle,
    fill: Color,
    outline: Option<Color>,
    width: f32,
    radius: f32,
) {
    let mut border = Border {
        color: Color::TRANSPARENT,
        width,
        radius: radius.into(),
    };
    if let Some(color) = outline {
        border.color = color;
    }
    renderer.fill_quad(
        Quad {
            bounds,
            border,
            ..Default::default()
        },
        fill,
    );
}

pub(super) fn preview(
    renderer: &mut Renderer,
    view: &GraphView<'_>,
    camera: &Interaction,
    point: Point,
) {
    match camera.active {
        Some(Gesture::Move {
            id, origin, start, ..
        }) => {
            if view.selected.binary_search(&id).is_err() {
                return;
            }
            if let Ok(position) = drag_position(origin, start, point, view.snap) {
                let dx = (i64::from(position.x()) - i64::from(origin.x())) as f32;
                let dy = (i64::from(position.y()) - i64::from(origin.y())) as f32;
                let ids = view.selected.iter().filter(|_| dx != 0.0 || dy != 0.0);
                for id in ids {
                    if let Some(node) = view.graph.node(*id) {
                        let mut bounds = node_bounds(node);
                        bounds.x += dx;
                        bounds.y += dy;
                        quad(
                            renderer,
                            bounds,
                            Color::TRANSPARENT,
                            Some(theme::colors().accent),
                        );
                    }
                }
            }
        }
        Some(Gesture::Frame {
            id,
            original,
            start,
            mode,
            ..
        }) => {
            if let Ok(rect) = drag_frame(original, start, point, mode, view.snap) {
                quad(
                    renderer,
                    frame_bounds(rect),
                    Color::TRANSPARENT,
                    Some(theme::colors().accent),
                );
                let dx =
                    (i64::from(rect.position().x()) - i64::from(original.position().x())) as f32;
                let dy =
                    (i64::from(rect.position().y()) - i64::from(original.position().y())) as f32;
                if dx != 0.0 || dy != 0.0 {
                    for node in view.graph.frame_members(id) {
                        let mut bounds = node_bounds(node);
                        bounds.x += dx;
                        bounds.y += dy;
                        quad(
                            renderer,
                            bounds,
                            Color::TRANSPARENT,
                            Some(theme::colors().accent),
                        );
                    }
                }
            }
        }
        Some(Gesture::Marquee { start, .. }) => {
            quad(
                renderer,
                marquee(start, point),
                theme::colors().accent.scale_alpha(0.12),
                Some(theme::colors().accent),
            );
        }
        Some(
            Gesture::Transfer {
                endpoint, output, ..
            }
            | Gesture::Link {
                endpoint, output, ..
            },
        ) => {
            if let Some(node) = view.graph.node(endpoint.node)
                && let Some(index) = (if output {
                    node.outputs()
                } else {
                    node.inputs()
                })
                .iter()
                .position(|spec| spec.pin == endpoint.pin)
            {
                let start = anchor(node, origin(node), output, index);
                let middle = (start.x + point.x) * 0.5;
                // Fixed-size quad preview: no tessellation, string or temporary
                // geometry vector on pointer motion.
                for bounds in [
                    Rectangle {
                        x: start.x.min(middle),
                        y: start.y,
                        width: (start.x - middle).abs().max(1.0),
                        height: 2.0,
                    },
                    Rectangle {
                        x: middle,
                        y: start.y.min(point.y),
                        width: 2.0,
                        height: (start.y - point.y).abs().max(1.0),
                    },
                    Rectangle {
                        x: middle.min(point.x),
                        y: point.y,
                        width: (middle - point.x).abs().max(1.0),
                        height: 2.0,
                    },
                ] {
                    quad(renderer, bounds, theme::colors().accent, None);
                }
            }
        }
        _ => {}
    }
}

const GRID: f32 = 20.0;
const MAJOR_EVERY: f32 = 5.0;

pub(super) fn grid(renderer: &mut Renderer, camera: &Interaction, bounds: Rectangle) {
    quad(renderer, bounds, theme::colors().canvas, None);
    let step = (GRID * camera.zoom).max(8.0);
    for (spacing, width, color) in [
        (step, 0.65, theme::colors().grid),
        (step * MAJOR_EVERY, 0.8, theme::colors().major_grid),
    ] {
        let mut x = bounds.x + camera.offset.x.rem_euclid(spacing);
        while x < bounds.x + bounds.width {
            let line = Rectangle { x, width, ..bounds };
            quad(renderer, line, color, None);
            x += spacing;
        }
        let mut y = bounds.y + camera.offset.y.rem_euclid(spacing);
        while y < bounds.y + bounds.height {
            let line = Rectangle {
                y,
                height: width,
                ..bounds
            };
            quad(renderer, line, color, None);
            y += spacing;
        }
    }
}

/// The words of the marks, shaped once and painted by reference.
pub(super) struct Words {
    error: Caption,
    warning: Caption,
    note: Caption,
    bang: Caption,
}

impl Words {
    pub(super) fn new() -> Self {
        let word = |text| Caption::new(String::from(text));
        Self {
            error: word("ERROR"),
            warning: word("WARNING"),
            note: word("NOTE"),
            bang: word("!"),
        }
    }
}

/// Each node the output has something to say about has a mark on its header and
/// a band under it. Resting the pointer on either reads what it says. Only
/// what is in `visible` is painted.
pub(super) fn flags(
    renderer: &mut Renderer,
    view: &GraphView<'_>,
    words: &Words,
    visible: Rectangle,
) {
    for flag in &view.flags {
        let Some(node) = view.graph.node(flag.node) else {
            continue;
        };
        let (band, mark) = (flag_band(node), flag_mark(node));
        if !band.intersects(&visible) && !mark.intersects(&visible) {
            continue;
        }
        let colors = theme::colors();
        let (fill, word) = match flag.level {
            Level::Error => (colors.red, &words.error),
            Level::Warning => (colors.accent, &words.warning),
            Level::Note | Level::Help => (colors.accent, &words.note),
        };
        mini_quad(renderer, band, fill, None, 0.0, 3.0);
        word.center(renderer, band);
        mini_quad(renderer, mark, fill, Some(Color::WHITE), 1.0, 9.0);
        words.bang.center(renderer, mark);
    }
}
