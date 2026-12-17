use super::GraphView;
use super::frames::{frame_bounds, handle};
use super::geometry::bounds as node_bounds;
use super::gesture::Interaction;
use super::shapes::{NodePaint, PIN_RADIUS, WireShape, node_geometry, node_size};
use crate::{studio::GraphTab, theme};
use iced::advanced::Renderer as _;
use iced::advanced::graphics::geometry::Renderer as _;
use iced::widget::canvas::{Cache, Group};
use iced::{Color, Rectangle, Renderer, Transformation, Vector, mouse};
use std::collections::BTreeMap;
use visual::graph::{EdgeId, FrameId, GraphError, NodeId, Revision};

mod layers;
mod order;
mod overlay;

use overlay::mini_quad;

const GRID: f32 = 20.0;

struct WirePaint {
    shape: WireShape,
    cache: Cache,
    seen: Revision,
}

struct FramePaint {
    appearance: Revision,
    cache: Cache,
}

pub struct Scene {
    order: order::DrawOrder,
    batches: layers::Batches,
    group: Group,
    revision: Option<Revision>,
    tab: Option<GraphTab>,
    frames: BTreeMap<FrameId, FramePaint>,
    nodes: BTreeMap<NodeId, NodePaint>,
    wires: BTreeMap<EdgeId, WirePaint>,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            order: order::DrawOrder::default(),
            batches: layers::Batches::default(),
            group: Group::unique(),
            revision: None,
            tab: None,
            frames: BTreeMap::new(),
            nodes: BTreeMap::new(),
            wires: BTreeMap::new(),
        }
    }
}

impl Scene {
    fn sync(&mut self, view: &GraphView<'_>) -> Result<(), GraphError> {
        if self.tab != Some(view.tab) {
            self.frames.clear();
            self.nodes.clear();
            self.wires.clear();
            self.revision = None;
            self.tab = Some(view.tab);
        }
        if self.revision == Some(view.revision) {
            return Ok(());
        }
        self.frames.retain(|id, _| view.graph.frame(*id).is_some());
        for frame in view.graph.frames() {
            let paint = self.frames.entry(frame.id()).or_insert_with(|| FramePaint {
                appearance: frame.appearance_revision(),
                cache: Cache::with_group(self.group),
            });
            if paint.appearance != frame.appearance_revision() {
                paint.appearance = frame.appearance_revision();
                paint.cache.clear();
            }
        }
        self.nodes.retain(|id, _| view.graph.node(*id).is_some());
        for node in view.graph.nodes() {
            let paint = self.nodes.entry(node.id()).or_insert_with(|| NodePaint {
                appearance: node.appearance_revision(),
                links: 0,
                next_links: 0,
                cache: Cache::with_group(self.group),
                detail: Cache::with_group(self.group),
            });
            paint.next_links = 0;
        }
        for link in view.graph.edges() {
            let (shape, output, input) = WireShape::resolve(view.graph, link)?;
            self.nodes
                .get_mut(&link.from.node)
                .ok_or(GraphError::MissingNode)?
                .next_links |= super::shapes::pin_bit(true, output);
            self.nodes
                .get_mut(&link.to.node)
                .ok_or(GraphError::MissingNode)?
                .next_links |= super::shapes::pin_bit(false, input);
            let paint = self.wires.entry(link.id).or_insert_with(|| WirePaint {
                shape,
                cache: Cache::with_group(self.group),
                seen: view.revision,
            });
            if paint.shape != shape {
                paint.shape = shape;
                paint.cache.clear();
            }
            paint.seen = view.revision;
        }
        for node in view.graph.nodes() {
            let paint = self
                .nodes
                .get_mut(&node.id())
                .ok_or(GraphError::MissingNode)?;
            if paint.appearance != node.appearance_revision() || paint.links != paint.next_links {
                paint.appearance = node.appearance_revision();
                paint.links = paint.next_links;
                paint.cache.clear();
                paint.detail.clear();
            }
        }
        self.wires.retain(|_, paint| paint.seen == view.revision);
        self.order.rebuild(view.graph, &self.nodes, &self.wires)?;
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
        if let Err(error) = self.sync(view) {
            // Never present a partially reconciled projection as valid.
            super::projection_failure(renderer, clip, error);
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
        });
        let layer = |renderer: &mut Renderer, draw: &mut dyn FnMut(&mut Renderer)| {
            renderer.with_layer(clip, |renderer| {
                renderer.with_transformation(transform, draw);
            });
        };
        let mut failure = None;
        layer(renderer, &mut |renderer| {
            failure = self.draw_frames(view, renderer, visible).err();
        });
        if let Err(error) = self.batches.plan(
            self.order
                .nodes(view.graph)
                .map(|node| (node.id(), node_bounds(node)))
                .filter(|(_, rect)| rect.intersects(&visible)),
        ) {
            failure = Some(error);
        }
        // Each layer opens with the outlines of the items below it: quads
        // precede meshes, so an outline sits above its node and below any
        // node that covers it.
        let mut below: &[(NodeId, Rectangle)] = &[];
        let mut batches = self.batches.iter();
        let mut batch = batches.next();
        let mut first = true;
        while first || batch.is_some() {
            layer(renderer, &mut |renderer| {
                if first {
                    self.draw_frame_selection(view, renderer);
                    self.draw_wires(renderer, visible);
                }
                self.outlines(view, renderer, below);
                if let Some(nodes) = batch
                    && let Err(error) = self.draw_nodes(view, camera, renderer, nodes)
                {
                    failure = Some(error);
                }
            });
            first = false;
            if let Some(nodes) = batch {
                below = nodes;
                batch = batches.next();
            }
        }
        layer(renderer, &mut |renderer| {
            self.outlines(view, renderer, below);
            if let Some(point) = cursor.position_in(bounds).map(|point| camera.world(point)) {
                overlay::preview(renderer, view, camera, point);
            }
        });
        renderer.with_layer(clip, |renderer| {
            overlay::minimap(renderer, view, &self.order, bounds, visible);
        });
        if let Some(error) = failure {
            super::projection_failure(renderer, clip, error);
        }
    }

    fn draw_frames(
        &self,
        view: &GraphView<'_>,
        renderer: &mut Renderer,
        visible: Rectangle,
    ) -> Result<(), GraphError> {
        for frame in view.graph.frames() {
            let rect = frame_bounds(frame.rect());
            if !rect.intersects(&visible) {
                continue;
            }
            let paint = self
                .frames
                .get(&frame.id())
                .ok_or(GraphError::MissingFrame)?;
            let geometry = paint.cache.draw(renderer, rect.size(), |canvas| {
                super::shapes::comment_geometry(canvas, frame)
            });
            renderer.with_translation(Vector::new(rect.x, rect.y), |renderer| {
                renderer.draw_geometry(geometry)
            });
        }
        Ok(())
    }

    fn draw_frame_selection(&self, view: &GraphView<'_>, renderer: &mut Renderer) {
        if let Some(frame) = view.selected_frame.and_then(|id| view.graph.frame(id)) {
            let rect = frame_bounds(frame.rect());
            quad(renderer, rect, Color::TRANSPARENT, Some(theme::ACCENT));
            quad(renderer, handle(rect), theme::ACCENT, None);
        }
    }

    fn draw_wires(&self, renderer: &mut Renderer, visible: Rectangle) {
        for paint in self.order.wires(&self.wires) {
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
    }

    fn draw_nodes(
        &self,
        view: &GraphView<'_>,
        camera: &Interaction,
        renderer: &mut Renderer,
        nodes: &[(NodeId, Rectangle)],
    ) -> Result<(), GraphError> {
        for (id, bounds) in nodes {
            let node = view.graph.node(*id).ok_or(GraphError::MissingNode)?;
            let paint = self.nodes.get(id).ok_or(GraphError::MissingNode)?;
            let detail = camera.zoom > 0.65;
            let cache = if detail { &paint.detail } else { &paint.cache };
            let geometry = cache.draw(renderer, node_size(node), |frame| {
                node_geometry(frame, node, paint.links, detail)
            });
            renderer.with_translation(Vector::new(bounds.x - PIN_RADIUS, bounds.y), |renderer| {
                renderer.draw_geometry(geometry);
            });
        }
        Ok(())
    }

    fn outlines(
        &self,
        view: &GraphView<'_>,
        renderer: &mut Renderer,
        nodes: &[(NodeId, Rectangle)],
    ) {
        for (id, bounds) in nodes {
            if self.order.is_selected(*id, view.selected) {
                quad(renderer, *bounds, Color::TRANSPARENT, Some(theme::ACCENT));
            }
        }
    }
}

fn quad(renderer: &mut Renderer, bounds: Rectangle, fill: Color, outline: Option<Color>) {
    mini_quad(
        renderer,
        bounds,
        fill,
        outline,
        if outline.is_some() { 2.0 } else { 0.0 },
        if outline.is_some() { 7.0 } else { 0.0 },
    );
}
