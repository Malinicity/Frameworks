use super::GraphView;
use super::gesture::{Gesture, Interaction};
use crate::theme;
use iced::advanced::Renderer as _;
use iced::advanced::graphics::geometry::Renderer as _;
use iced::advanced::renderer::Quad;
use iced::widget::canvas::{self, Cache, Frame, Path, Stroke};
use iced::{Border, Color, Point, Rectangle, Renderer, Size, Transformation, Vector, mouse};
use std::collections::BTreeMap;
use visual::graph::{EdgeId, GraphError, Kind, Node, NodeId, Revision, ValueType};

pub const WIDTH: f32 = 180.0;
pub const HEIGHT: f32 = 96.0;
const GRID: f32 = 24.0;
const PIN_RADIUS: f32 = 4.5;
const WIRE_PADDING: f32 = 4.0;

pub fn origin(node: &Node) -> Point {
    Point::new(node.position().x() as f32, node.position().y() as f32)
}

pub fn anchor(position: Point, output: bool, index: usize) -> Point {
    Point::new(
        position.x + if output { WIDTH } else { 0.0 },
        position.y + 42.0 + index as f32 * 25.0,
    )
}

fn tint(ty: ValueType) -> Color {
    match ty {
        ValueType::Execution => theme::TEXT,
        ValueType::Float => theme::GREEN,
        ValueType::Boolean => theme::RED,
    }
}

fn label(frame: &mut Frame, content: &str, position: Point, size: f32, color: Color) {
    // Owned Canvas text is created only on explicit geometry invalidation.
    frame.fill_text(canvas::Text {
        content: content.to_owned(),
        position,
        size: size.into(),
        color,
        ..Default::default()
    });
}

fn node_geometry(frame: &mut Frame, node: &Node) {
    let point = Point::new(PIN_RADIUS, 0.0);
    let body = Path::rounded_rectangle(point, Size::new(WIDTH, HEIGHT), 6.0.into());
    frame.fill(&body, theme::PANEL);
    frame.stroke(&body, Stroke::default().with_color(theme::BORDER));
    let header = match node.kind() {
        Kind::Damage => Color::from_rgb(0.31, 0.18, 0.21),
        Kind::Health | Kind::SetHealth => Color::from_rgb(0.19, 0.29, 0.22),
        _ => theme::RAISED,
    };
    frame.fill(
        &Path::rounded_rectangle(
            Point::new(point.x + 2.0, 2.0),
            Size::new(WIDTH - 4.0, 28.0),
            4.0.into(),
        ),
        header,
    );
    label(
        frame,
        node.title(),
        Point::new(point.x + 9.0, 8.0),
        13.0,
        theme::TEXT,
    );
    for (output, pins) in [(false, node.kind().inputs()), (true, node.kind().outputs())] {
        for (index, (pin, ty)) in pins.iter().enumerate() {
            let point = anchor(point, output, index);
            if *ty == ValueType::Execution {
                frame.fill(
                    &Path::rectangle(
                        Point::new(point.x - 3.5, point.y - 3.5),
                        Size::new(7.0, 7.0),
                    ),
                    tint(*ty),
                );
            } else {
                frame.fill(&Path::circle(point, PIN_RADIUS), tint(*ty));
            }
            label(
                frame,
                pin.label(),
                Point::new(
                    if output {
                        point.x - 66.0
                    } else {
                        point.x + 10.0
                    },
                    point.y - 7.0,
                ),
                11.0,
                theme::MUTED,
            );
        }
    }
}

struct NodePaint {
    // Derived presentation cache key, never consulted by domain admission.
    appearance: Revision,
    cache: Cache,
}

fn node_size() -> Size {
    Size::new(WIDTH + PIN_RADIUS * 2.0, HEIGHT + 1.0)
}

#[derive(Clone, Copy, PartialEq)]
struct WireShape {
    from: Point,
    to: Point,
    color: Color,
}

impl WireShape {
    fn reach(self) -> f32 {
        ((self.to.x - self.from.x).abs() * 0.5).max(40.0)
    }

    fn bounds(self) -> Rectangle {
        let reach = self.reach();
        Rectangle {
            x: self.from.x.min(self.to.x) - reach - WIRE_PADDING,
            y: self.from.y.min(self.to.y) - WIRE_PADDING,
            width: (self.from.x - self.to.x).abs() + 2.0 * reach + 2.0 * WIRE_PADDING,
            height: (self.from.y - self.to.y).abs() + 2.0 * WIRE_PADDING,
        }
    }

    fn draw(self, frame: &mut Frame) {
        let bounds = self.bounds();
        let offset = Vector::new(bounds.x, bounds.y);
        let from = self.from - offset;
        let to = self.to - offset;
        let reach = self.reach();
        let path = Path::new(|builder| {
            builder.move_to(from);
            builder.bezier_curve_to(
                Point::new(from.x + reach, from.y),
                Point::new(to.x - reach, to.y),
                to,
            );
        });
        frame.stroke(
            &path,
            Stroke::default().with_color(self.color).with_width(2.0),
        );
    }
}

struct WirePaint {
    shape: WireShape,
    cache: Cache,
    seen: Revision,
}

#[derive(Default)]
pub struct Scene {
    revision: Option<Revision>,
    nodes: BTreeMap<NodeId, NodePaint>,
    wires: BTreeMap<EdgeId, WirePaint>,
}

impl Scene {
    fn sync(&mut self, view: &GraphView<'_>, renderer: &Renderer) -> Result<(), GraphError> {
        if self.revision == Some(view.revision) {
            return Ok(());
        }
        self.nodes.retain(|id, _| view.graph.node(*id).is_some());
        for node in view.graph.nodes() {
            let paint = self.nodes.entry(node.id()).or_insert_with(|| NodePaint {
                appearance: node.appearance_revision(),
                cache: Cache::new(),
            });
            if paint.appearance != node.appearance_revision() {
                paint.appearance = node.appearance_revision();
                paint.cache.clear();
            }
            // Warm geometry at document changes, not camera movement.
            drop(
                paint
                    .cache
                    .draw(renderer, node_size(), |frame| node_geometry(frame, node)),
            );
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
            let ty = view.graph.connection_type(link.from, link.to)?;
            let shape = WireShape {
                from: anchor(origin(source), true, output),
                to: anchor(origin(target), false, input),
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
            let step = GRID * camera.zoom;
            let mut x = bounds.x + camera.offset.x.rem_euclid(step);
            while x < bounds.x + bounds.width {
                quad(
                    renderer,
                    Rectangle {
                        x,
                        y: bounds.y,
                        width: 0.5,
                        height: bounds.height,
                    },
                    theme::PANEL,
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
                        height: 0.5,
                    },
                    theme::PANEL,
                    None,
                );
                y += step;
            }
            renderer.with_transformation(transform, |renderer| {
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
                    let bounds = Rectangle::new(point, Size::new(WIDTH, HEIGHT));
                    if !bounds.intersects(&visible) {
                        continue;
                    }
                    if let Some(paint) = self.nodes.get(&node.id()) {
                        let geometry = paint
                            .cache
                            .draw(renderer, node_size(), |frame| node_geometry(frame, node));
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
        });
    }
}

fn quad(renderer: &mut Renderer, bounds: Rectangle, fill: Color, outline: Option<Color>) {
    let border = outline.map_or_else(Border::default, |color| Border {
        color,
        width: 2.0,
        radius: 6.0.into(),
    });
    renderer.fill_quad(
        Quad {
            bounds,
            border,
            ..Default::default()
        },
        fill,
    );
}

fn preview(renderer: &mut Renderer, view: &GraphView<'_>, camera: &Interaction, point: Point) {
    match camera.active {
        Some(Gesture::Move { origin, start, .. }) => {
            let top = Point::new(
                origin.x() as f32 + point.x - start.x,
                origin.y() as f32 + point.y - start.y,
            );
            quad(
                renderer,
                Rectangle::new(top, Size::new(WIDTH, HEIGHT)),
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
                let start = anchor(origin(node), true, index);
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
