use super::GraphView;
use super::geometry::{COMMENT_FRAME, Minimap, anchor, bounds as node_bounds, origin, size};
use super::gesture::{Gesture, Interaction};
use super::shapes::{NodePaint, PIN_RADIUS, WireShape, node_geometry, node_size, tint};
use crate::{studio::GraphTab, theme};
use iced::advanced::Renderer as _;
use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::renderer::Quad;
use iced::widget::canvas::Cache;
use iced::{Border, Color, Point, Rectangle, Renderer, Transformation, Vector, mouse};
use std::collections::BTreeMap;
use visual::graph::{EdgeId, GraphError, NodeId, Revision};

const GRID: f32 = 20.0;

struct WirePaint {
    shape: WireShape,
    cache: Cache,
    seen: Revision,
}

#[derive(Default)]
pub struct Scene {
    revision: Option<Revision>,
    tab: Option<GraphTab>,
    comment: Cache,
    nodes: BTreeMap<NodeId, NodePaint>,
    wires: BTreeMap<EdgeId, WirePaint>,
}

impl Scene {
    fn sync(&mut self, view: &GraphView<'_>, renderer: &Renderer) -> Result<(), GraphError> {
        if self.tab != Some(view.tab) {
            self.nodes.clear();
            self.wires.clear();
            self.revision = None;
            self.tab = Some(view.tab);
        }
        if self.revision == Some(view.revision) {
            return Ok(());
        }
        self.nodes.retain(|id, _| view.graph.node(*id).is_some());
        for node in view.graph.nodes() {
            let paint = self.nodes.entry(node.id()).or_insert_with(|| NodePaint {
                appearance: node.appearance_revision(),
                links: 0,
                next_links: 0,
                cache: Cache::new(),
                detail: Cache::new(),
            });
            paint.next_links = 0;
        }
        for link in view.graph.edges() {
            let source = view
                .graph
                .node(link.from.node)
                .ok_or(GraphError::MissingNode)?;
            let target = view
                .graph
                .node(link.to.node)
                .ok_or(GraphError::MissingNode)?;
            let output = source
                .kind()
                .outputs()
                .iter()
                .position(|(p, _)| *p == link.from.pin)
                .ok_or(GraphError::InvalidPin)?;
            let input = target
                .kind()
                .inputs()
                .iter()
                .position(|(p, _)| *p == link.to.pin)
                .ok_or(GraphError::InvalidPin)?;
            self.nodes.get_mut(&source.id()).ok_or(GraphError::MissingNode)?.next_links |= super::shapes::pin_bit(true, output);
            self.nodes.get_mut(&target.id()).ok_or(GraphError::MissingNode)?.next_links |= super::shapes::pin_bit(false, input);
            let ty = view.graph.connection_type(link.from, link.to)?;
            let shape = WireShape {
                from: anchor(source, origin(source), true, output),
                to: anchor(target, origin(target), false, input),
                color: tint(ty),
            };
            let paint = self.wires.entry(link.id).or_insert_with(|| WirePaint {
                shape,
                cache: Cache::new(),
                seen: view.revision,
            });
            if paint.shape != shape {
                paint.shape = shape;
                paint.cache.clear();
            }
            paint.seen = view.revision;
            drop(
                paint
                    .cache
                    .draw(renderer, shape.bounds().size(), |frame| shape.draw(frame)),
            );
        }
        for node in view.graph.nodes() {
            let paint = self.nodes.get_mut(&node.id()).ok_or(GraphError::MissingNode)?;
            if paint.appearance != node.appearance_revision() || paint.links != paint.next_links {
                paint.appearance = node.appearance_revision();
                paint.links = paint.next_links;
                paint.cache.clear();
                paint.detail.clear();
            }
            // Both detail levels are prepared on a document revision, not a zoom event.
            drop(paint.cache.draw(renderer, node_size(node), |frame| node_geometry(frame, node, paint.links, false)));
            drop(paint.detail.draw(renderer, node_size(node), |frame| node_geometry(frame, node, paint.links, true)));
        }
        self.wires.retain(|_, paint| paint.seen == view.revision);
        self.revision = Some(view.revision);
        Ok(())
    }

    pub fn draw(
        &mut self,
        view: &GraphView<'_>,
        camera: &Interaction,
        renderer: &mut Renderer,
        bounds: Rectangle,
        clip: Rectangle,
        cursor: mouse::Cursor,
    ) {
        if self.sync(view, renderer).is_err() {
            // Never present a partially reconciled projection as valid.
            quad(renderer, bounds, theme::RED, None);
            return;
        }
        let transform =
            Transformation::translate(bounds.x + camera.offset.x, bounds.y + camera.offset.y)
                * Transformation::scale(camera.zoom);
        let visible = clip * transform.inverse();
        renderer.with_layer(clip, |renderer| {
            quad(renderer, bounds, theme::CANVAS, None);
            let step = (GRID * camera.zoom).max(8.0);
            let mut x = bounds.x + camera.offset.x.rem_euclid(step);
            while x < bounds.x + bounds.width {
                quad(
                    renderer,
                    Rectangle {
                        x,
                        y: bounds.y,
                        width: 0.65,
                        height: bounds.height,
                    },
                    theme::GRID,
                    None,
                );
                x += step;
            }
            let mut y = bounds.y + camera.offset.y.rem_euclid(step);
            while y < bounds.y + bounds.height {
                quad(
                    renderer,
                    Rectangle {
                        x: bounds.x,
                        y,
                        width: bounds.width,
                        height: 0.65,
                    },
                    theme::GRID,
                    None,
                );
                y += step;
            }
            let major = step * 5.0;
            let mut x = bounds.x + camera.offset.x.rem_euclid(major);
            while x < bounds.x + bounds.width {
                quad(
                    renderer,
                    Rectangle {
                        x,
                        y: bounds.y,
                        width: 0.8,
                        height: bounds.height,
                    },
                    theme::MAJOR_GRID,
                    None,
                );
                x += major;
            }
            let mut y = bounds.y + camera.offset.y.rem_euclid(major);
            while y < bounds.y + bounds.height {
                quad(
                    renderer,
                    Rectangle {
                        x: bounds.x,
                        y,
                        width: bounds.width,
                        height: 0.8,
                    },
                    theme::MAJOR_GRID,
                    None,
                );
                y += major;
            }
            renderer.with_transformation(transform, |renderer| {
                if view.tab == GraphTab::Event {
                    let geometry = self.comment.draw(renderer, COMMENT_FRAME.size(), super::shapes::comment_geometry);
                    renderer.with_translation(Vector::new(COMMENT_FRAME.x, COMMENT_FRAME.y), |renderer| {
                        renderer.draw_geometry(geometry);
                    });
                }
                for paint in self.wires.values() {
                    let bounds = paint.shape.bounds();
                    if bounds.intersects(&visible) {
                        let geometry = paint
                            .cache
                            .draw(renderer, bounds.size(), |frame| paint.shape.draw(frame));
                        renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| {
                            renderer.draw_geometry(geometry);
                        });
                    }
                }
                for node in view.graph.nodes() {
                    let point = origin(node);
                    let bounds = node_bounds(node);
                    if !bounds.intersects(&visible) {
                        continue;
                    }
                    if let Some(paint) = self.nodes.get(&node.id()) {
                        let detail = camera.zoom > 0.65;
                        let cache = if detail { &paint.detail } else { &paint.cache };
                        let geometry = cache.draw(renderer, node_size(node), |frame| node_geometry(frame, node, paint.links, detail));
                        renderer.with_translation(
                            Vector::new(point.x - PIN_RADIUS, point.y),
                            |renderer| {
                                renderer.draw_geometry(geometry);
                            },
                        );
                    } else {
                        quad(renderer, bounds, theme::RED, None);
                    }
                    if view.selected == Some(node.id()) {
                        quad(renderer, bounds, Color::TRANSPARENT, Some(theme::ACCENT));
                    }
                }
                if let Some(point) = cursor.position_in(bounds).map(|point| camera.world(point)) {
                    preview(renderer, view, camera, point);
                }
            });
            if view.minimap && let Some(map) = Minimap::new(view.graph, bounds) {
                mini_quad(renderer, map.rect, theme::DOCK, Some(Color::from_rgb8(109, 101, 88)), 1.0, 5.0);
                renderer.with_layer(map.rect, |renderer| {
                    for node in view.graph.nodes() {
                        let color = super::shapes::header_color(node.kind());
                        mini_quad(renderer, map.project(node_bounds(node)), color, Some(Color::from_rgb8(119,119,119)), 0.4, 1.0);
                    }
                    mini_quad(renderer, map.project(visible), Color::TRANSPARENT, Some(theme::ACCENT), 0.8, 0.0);
                });
            }
        });
    }
}

fn mini_quad(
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

fn quad(renderer: &mut Renderer, bounds: Rectangle, fill: Color, outline: Option<Color>) {
    mini_quad(renderer, bounds, fill, outline, if outline.is_some() { 2.0 } else { 0.0 }, if outline.is_some() { 7.0 } else { 0.0 });
}

fn preview(renderer: &mut Renderer, view: &GraphView<'_>, camera: &Interaction, point: Point) {
    match camera.active {
        Some(Gesture::Move {
            id, origin, start, ..
        }) => {
            let Some(node) = view.graph.node(id) else {
                return;
            };
            let top = Point::new(
                origin.x() as f32 + point.x - start.x,
                origin.y() as f32 + point.y - start.y,
            );
            quad(
                renderer,
                Rectangle::new(top, size(node)),
                Color::TRANSPARENT,
                Some(theme::ACCENT),
            );
        }
        Some(Gesture::Link { from, .. }) => {
            if let Some(node) = view.graph.node(from.node)
                && let Some(index) = node
                    .kind()
                    .outputs()
                    .iter()
                    .position(|(pin, _)| *pin == from.pin)
            {
                let start = anchor(node, origin(node), true, index);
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
                    quad(renderer, bounds, theme::ACCENT, None);
                }
            }
        }
        _ => {}
    }
}
