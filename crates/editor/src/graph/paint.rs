use super::GraphView;
use super::frames::{frame_bounds, handle};
use super::geometry::{CORNER_RADIUS, bounds as node_bounds, paint_bounds, text_bounds};
use super::gesture::Interaction;
use super::shapes::{Detail, FULL_DETAIL, NodePaint, WireShape, node_geometry};
use crate::{studio::GraphTab, theme};
use iced::advanced::Renderer as _;
use iced::advanced::graphics::geometry::Renderer as _;
use iced::widget::canvas::{Cache, Group};
use iced::{Color, Rectangle, Renderer, Transformation, Vector, mouse};
use layers::{Extent, Placed};
use std::collections::BTreeMap;
use visual::graph::{EdgeId, FrameId, Graph, GraphError, Node, NodeId, Revision};

mod clip;
mod layers;
mod order;
mod overlay;
pub(in crate::graph) mod trace;

use overlay::mini_quad;

/// Height of the opaque comment header that carries the frame title.
const FRAME_HEADER: f32 = 30.0;
/// Shadow coverage saturates to within one 8-bit step before this count.
const MAX_SHADOWS: u8 = 8;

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
    plan: layers::Planner,
    /// Selection the current plan reserved outline levels for.
    outlined: Vec<NodeId>,
    /// Frames in painter order, marked where a new layer must begin.
    frame_order: Vec<(FrameId, bool)>,
    group: Group,
    revision: Option<Revision>,
    tab: Option<GraphTab>,
    declared: u64,
    contrast: crate::theme::Contrast,
    frames: BTreeMap<FrameId, FramePaint>,
    nodes: BTreeMap<NodeId, NodePaint>,
    wires: BTreeMap<EdgeId, WirePaint>,
    replacing: trace::Caption,
    words: overlay::Words,
    clip: Option<clip::Clip>,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            order: order::DrawOrder::default(),
            plan: layers::Planner::default(),
            outlined: Vec::new(),
            frame_order: Vec::new(),
            group: Group::unique(),
            revision: None,
            tab: None,
            declared: 0,
            contrast: crate::theme::contrast(),
            frames: BTreeMap::new(),
            nodes: BTreeMap::new(),
            wires: BTreeMap::new(),
            replacing: trace::Caption::new(String::from("Replaces this connection")),
            words: overlay::Words::new(),
            clip: None,
        }
    }
}

impl Scene {
    /// Reconcile the projection. Camera changes never reach the work below:
    /// caches and order follow the revision, the plan also follows selection.
    fn sync(&mut self, view: &GraphView<'_>) -> Result<(), GraphError> {
        let contrast = crate::theme::contrast();
        if self.tab != Some(view.tab) || self.contrast != contrast {
            self.contrast = contrast;
            self.frames.clear();
            self.nodes.clear();
            self.wires.clear();
            self.revision = None;
            self.tab = Some(view.tab);
        }
        if self.declared != view.declared {
            // Nodes show values that declarations give, or name.
            self.declared = view.declared;
            self.nodes.clear();
            self.revision = None;
        }
        let reconcile = self.revision != Some(view.revision);
        if !reconcile && self.outlined == view.selected {
            return Ok(());
        }
        if reconcile {
            self.revision = None;
            self.reconcile(view)?;
        }
        self.outlined.clear();
        self.outlined
            .try_reserve(view.selected.len())
            .map_err(|_| GraphError::Capacity)?;
        let order = &self.order;
        self.plan.rebuild(
            order.len(),
            order.nodes(view.graph).map(|node| {
                (
                    node.id(),
                    surface(node, order.is_selected(node.id(), view.selected)),
                )
            }),
        )?;
        self.outlined.extend_from_slice(view.selected);
        self.revision = Some(view.revision);
        Ok(())
    }

    fn reconcile(&mut self, view: &GraphView<'_>) -> Result<(), GraphError> {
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
        plan_frames(view.graph, &mut self.frame_order)?;
        self.nodes.retain(|id, _| view.graph.node(*id).is_some());
        for node in view.graph.nodes() {
            let paint = self
                .nodes
                .entry(node.id())
                .or_insert_with(|| NodePaint::new(node.appearance_revision(), self.group));
            paint.next_links = 0;
            paint.next_shadows = 1;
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
        self.wires.retain(|_, paint| paint.seen == view.revision);
        self.order.rebuild(view.graph, &self.wires)?;
        for id in self.order.covering() {
            let paint = self.nodes.get_mut(&id).ok_or(GraphError::MissingNode)?;
            paint.next_shadows = paint.next_shadows.saturating_add(1).min(MAX_SHADOWS);
        }
        for node in view.graph.nodes() {
            let paint = self
                .nodes
                .get_mut(&node.id())
                .ok_or(GraphError::MissingNode)?;
            if paint.appearance != node.appearance_revision()
                || paint.links != paint.next_links
                || paint.shadows != paint.next_shadows
            {
                paint.appearance = node.appearance_revision();
                paint.links = paint.next_links;
                paint.shadows = paint.next_shadows;
                paint.clear();
            }
        }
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
        self.reclip(view, clip, visible);
        let window = extent(visible);
        renderer.with_layer(clip, |renderer| {
            overlay::grid(renderer, camera, bounds);
        });
        let layer = |renderer: &mut Renderer, draw: &mut dyn FnMut(&mut Renderer)| {
            renderer.with_layer(clip, |renderer| {
                renderer.with_transformation(transform, draw);
            });
        };
        let mut failure = None;
        for run in self.frame_order.chunk_by(|_, (_, begins)| !begins) {
            layer(renderer, &mut |renderer| {
                if let Err(error) = self.draw_frames(view, renderer, visible, run) {
                    failure = Some(error);
                }
            });
        }
        // Each layer opens with the outlines of the level below it: quads
        // precede meshes, so an outline sits above its node and below any
        // node that covers it. The pins of an outlined node follow its quad.
        let mut below: &[Placed] = &[];
        let mut runs = self
            .plan
            .placed()
            .chunk_by(|a, b| a.level == b.level)
            .filter(|run| run.iter().any(|item| item.paint.intersects(window)));
        let mut run = runs.next();
        let mut first = true;
        while first || run.is_some() {
            layer(renderer, &mut |renderer| {
                if first {
                    self.draw_frame_selection(view, renderer);
                    self.draw_wires(renderer, visible);
                }
                self.outlines(view, renderer, window, below);
                if let Some(nodes) = run
                    && let Err(error) = self.draw_nodes(view, camera, renderer, window, nodes)
                {
                    failure = Some(error);
                }
            });
            first = false;
            if let Some(nodes) = run {
                below = nodes;
                run = runs.next();
            }
        }
        let mut said: Option<(&trace::Caption, iced::Point)> = None;
        layer(renderer, &mut |renderer| {
            self.outlines(view, renderer, window, below);
            overlay::flags(renderer, view, &self.words, visible);
            if let Some(point) = cursor.position_in(bounds).map(|point| camera.world(point)) {
                overlay::preview(renderer, view, camera, point);
                let caption = trace::draw(renderer, view, camera, point, &self.replacing);
                said = caption.map(|caption| (caption, point));
            }
        });
        renderer.with_layer(clip, |renderer| {
            overlay::minimap(renderer, view, &self.order, bounds, visible);
        });
        if let Some((caption, point)) = said {
            layer(renderer, &mut |renderer| {
                caption.draw(renderer, camera, point, bounds.size())
            });
        }
        if let Some(error) = failure {
            super::projection_failure(renderer, clip, error);
        }
    }

    fn draw_frames(
        &self,
        view: &GraphView<'_>,
        renderer: &mut Renderer,
        visible: Rectangle,
        run: &[(FrameId, bool)],
    ) -> Result<(), GraphError> {
        for (id, _) in run {
            let frame = view.graph.frame(*id).ok_or(GraphError::MissingFrame)?;
            let rect = frame_bounds(frame.rect());
            if !rect.intersects(&visible) {
                continue;
            }
            let paint = self.frames.get(id).ok_or(GraphError::MissingFrame)?;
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
            quad(
                renderer,
                rect,
                Color::TRANSPARENT,
                Some(theme::colors().accent),
            );
            quad(renderer, handle(rect), theme::colors().accent, None);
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
        window: Extent,
        run: &[Placed],
    ) -> Result<(), GraphError> {
        for item in run.iter().filter(|item| item.paint.intersects(window)) {
            let node = view.graph.node(item.id).ok_or(GraphError::MissingNode)?;
            let paint = self.nodes.get(&item.id).ok_or(GraphError::MissingNode)?;
            let detail = match item.text {
                layers::Text::Covered => Detail::Bare,
                layers::Text::Shown if camera.zoom > FULL_DETAIL => Detail::Full,
                layers::Text::Shown => Detail::Plain,
            };
            let area = paint_bounds(node);
            let geometry = paint.cache(detail).draw(renderer, area.size(), |frame| {
                node_geometry(frame, (node, view.symbols), paint, detail)
            });
            renderer.with_translation(Vector::new(area.x, area.y), |renderer| {
                renderer.draw_geometry(geometry);
            });
        }
        Ok(())
    }

    fn outlines(
        &self,
        view: &GraphView<'_>,
        renderer: &mut Renderer,
        window: Extent,
        run: &[Placed],
    ) {
        if view.selected.is_empty() {
            return;
        }
        for item in run.iter().filter(|item| item.paint.intersects(window)) {
            if self.order.is_selected(item.id, view.selected)
                && let Some(node) = view.graph.node(item.id)
            {
                quad(
                    renderer,
                    node_bounds(node),
                    Color::TRANSPARENT,
                    Some(theme::colors().accent),
                );
                if let Some(paint) = self.nodes.get(&item.id) {
                    paint.draw_pins(renderer, node);
                }
            }
        }
    }
}

fn extent(rect: Rectangle) -> Extent {
    Extent {
        left: rect.x,
        top: rect.y,
        right: rect.x + rect.width,
        bottom: rect.y + rect.height,
    }
}

fn surface(node: &Node, outlined: bool) -> layers::Surface {
    let opaque = node.properties().enabled.then(|| layers::Cover {
        body: extent(node_bounds(node)),
        radius: CORNER_RADIUS,
    });
    layers::Surface {
        paint: extent(paint_bounds(node)),
        text: extent(text_bounds(node)),
        cover: opaque,
        outlined,
    }
}

/// A frame begins a new layer when it reaches the title of a frame already
/// in the current one; otherwise that title would be painted above it.
fn plan_frames(graph: &Graph, order: &mut Vec<(FrameId, bool)>) -> Result<(), GraphError> {
    order.clear();
    order
        .try_reserve(graph.frames().count())
        .map_err(|_| GraphError::Capacity)?;
    let mut start = 0;
    for frame in graph.frames() {
        let rect = extent(frame_bounds(frame.rect()));
        let begins = order.iter().skip(start).any(|(id, _)| {
            graph.frame(*id).is_some_and(|below| {
                let mut title = extent(frame_bounds(below.rect()));
                title.bottom = title.top + FRAME_HEADER;
                title.intersects(rect)
            })
        });
        if begins {
            start = order.len();
        }
        order.push((frame.id(), begins));
    }
    Ok(())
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

#[cfg(test)]
mod tests;
