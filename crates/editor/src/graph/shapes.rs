use super::geometry::{anchor, size};
use crate::theme;
use iced::advanced::text::{self, Paragraph as _};
use iced::widget::canvas::{self, Cache, Frame, Path, Stroke};
use iced::{Color, Point, Rectangle, Size, Vector};
use visual::graph::{CommentFrame, Graph, GraphError, Kind, Link, Node, Revision, ValueType};

pub(super) const PIN_RADIUS: f32 = 4.5;
const WIRE_PADDING: f32 = 4.0;

pub(super) fn tint(ty: ValueType) -> Color {
    match ty {
        ValueType::Execution => Color::from_rgb8(224, 222, 216),
        ValueType::Float => theme::DATA,
        ValueType::Boolean => theme::RED,
        ValueType::Text => theme::ACCENT,
    }
}

fn label(frame: &mut Frame, content: &str, position: Point, size: f32, color: Color) {
    // Owned Canvas text is created only on explicit geometry invalidation.
    frame.fill_text(canvas::Text {
        content: content.to_owned(),
        position,
        size: size.into(),
        color,
        shaping: text::Shaping::Advanced,
        ..Default::default()
    });
}

fn title_width(value: &str, size: f32) -> f32 {
    type Paragraph = <iced::Renderer as text::Renderer>::Paragraph;
    Paragraph::with_text(text::Text {
        content: value,
        bounds: Size::new(f32::INFINITY, f32::INFINITY),
        size: size.into(),
        line_height: text::LineHeight::default(),
        font: iced::Font::default(),
        align_x: text::Alignment::Left,
        align_y: iced::alignment::Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
    })
    .min_width()
}

fn fitted_title(title: String, width: f32, size: f32) -> String {
    if title_width(&title, size) <= width {
        return title;
    }
    // Value segments extended grapheme clusters. Only measure on cache rebuild.
    let clusters = iced::widget::text_input::Value::new(&title);
    let mut low = 0;
    let mut high = clusters.len();
    let mut best = String::from("…");
    while low < high {
        let mid = low + (high - low) / 2;
        let mut candidate = clusters.until(mid).to_string();
        candidate.push('…');
        if title_width(&candidate, size) <= width {
            best = candidate;
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    best
}

pub(super) fn pin_bit(output: bool, index: usize) -> u8 {
    1 << (index + if output { 2 } else { 0 })
}

pub(super) fn node_geometry(frame: &mut Frame, node: &Node, links: u8, detail: bool) {
    let opacity = if node.properties().enabled { 1.0 } else { 0.45 };
    let point = Point::new(PIN_RADIUS, 0.0);
    let metrics = size(node);
    let body = Path::rounded_rectangle(point, metrics, 7.0.into());
    frame.fill(
        &Path::rounded_rectangle(point + Vector::new(2.0, 4.0), metrics, 7.0.into()),
        Color::BLACK.scale_alpha(0.55),
    );
    frame.fill(&body, theme::NODE.scale_alpha(opacity));
    frame.stroke(
        &body,
        Stroke::default().with_color(theme::NODE_BORDER.scale_alpha(opacity)),
    );
    frame.fill(
        &Path::new(|path| {
            path.move_to(Point::new(point.x + 7.0, 0.0));
            path.line_to(Point::new(point.x + metrics.width - 7.0, 0.0));
            path.quadratic_curve_to(
                Point::new(point.x + metrics.width, 0.0),
                Point::new(point.x + metrics.width, 7.0),
            );
            path.line_to(Point::new(point.x + metrics.width, 29.0));
            path.line_to(Point::new(point.x, 29.0));
            path.line_to(Point::new(point.x, 7.0));
            path.quadratic_curve_to(point, Point::new(point.x + 7.0, 0.0));
            path.close();
        }),
        header_color(node.kind()).scale_alpha(opacity),
    );
    let mut title = String::new();
    title.push_str(match node.kind() {
        Kind::Damage => "◇ ",
        Kind::Health
        | Kind::SetHealth
        | Kind::Death
        | Kind::Constant
        | Kind::Multiply
        | Kind::Function => "ƒ ",
        Kind::Subtract => "− ",
        Kind::Add => "+ ",
        _ => "",
    });
    title.push_str(node.title());
    let title = fitted_title(title, metrics.width - 24.0, 13.0);
    label(
        frame,
        &title,
        Point::new(point.x + 12.0, 7.0),
        13.0,
        theme::TEXT.scale_alpha(opacity),
    );
    if node.properties().breakpoint {
        let dot = Path::circle(point + Vector::new(1.0, 5.0), 5.0);
        frame.fill(&dot, theme::RED);
        frame.stroke(&dot, Stroke::default().with_color(Color::WHITE));
    }
    for (output, pins) in [(false, node.kind().inputs()), (true, node.kind().outputs())] {
        for (index, (pin, ty)) in pins.iter().enumerate() {
            let point = anchor(node, point, output, index);
            let linked = links & pin_bit(output, index) != 0;
            let pin_shape = if *ty == ValueType::Execution {
                Path::new(|path| {
                    path.move_to(Point::new(point.x - 5.0, point.y - 5.0));
                    path.line_to(Point::new(point.x + 5.0, point.y));
                    path.line_to(Point::new(point.x - 5.0, point.y + 5.0));
                    path.close();
                })
            } else {
                Path::circle(point, PIN_RADIUS)
            };
            frame.fill(
                &pin_shape,
                if linked {
                    tint(*ty).scale_alpha(opacity)
                } else {
                    theme::NODE.scale_alpha(opacity)
                },
            );
            frame.stroke(
                &pin_shape,
                Stroke::default()
                    .with_color(tint(*ty).scale_alpha(opacity))
                    .with_width(if *ty == ValueType::Execution {
                        1.4
                    } else {
                        1.7
                    }),
            );
            let position = Point::new(
                if output {
                    point.x
                        - 13.0
                        - if *ty == ValueType::Execution {
                            0.0
                        } else {
                            ty.label().len() as f32 * 5.4 + 4.0
                        }
                } else {
                    point.x + 13.0
                },
                point.y - 7.0,
            );
            frame.fill_text(canvas::Text {
                content: pin.label().to_owned(),
                position,
                size: 11.5.into(),
                color: theme::TEXT.scale_alpha(opacity),
                align_x: if output {
                    iced::advanced::text::Alignment::Right
                } else {
                    iced::advanced::text::Alignment::Left
                },
                ..Default::default()
            });
            if *ty != ValueType::Execution {
                frame.fill_text(canvas::Text {
                    content: ty.label().to_owned(),
                    position: Point::new(
                        if output {
                            point.x - 13.0
                        } else {
                            point.x + 17.0 + pin.label().len() as f32 * 5.7
                        },
                        point.y - 5.0,
                    ),
                    size: 9.0.into(),
                    color: tint(*ty).scale_alpha(opacity),
                    align_x: if output {
                        iced::advanced::text::Alignment::Right
                    } else {
                        iced::advanced::text::Alignment::Left
                    },
                    ..Default::default()
                });
                if !output && !linked && detail {
                    frame.fill_text(canvas::Text {
                        content: match ty {
                            ValueType::Float => "0.0",
                            ValueType::Boolean => "false",
                            ValueType::Text => "\"\"",
                            ValueType::Execution => "",
                        }
                        .to_owned(),
                        position: Point::new(point.x + metrics.width - 14.0, point.y - 5.0),
                        size: 10.0.into(),
                        color: theme::MUTED.scale_alpha(opacity),
                        align_x: iced::advanced::text::Alignment::Right,
                        ..Default::default()
                    });
                }
            }
        }
    }
}

pub(super) struct NodePaint {
    // Derived presentation cache key, never consulted by domain admission.
    pub(super) appearance: Revision,
    pub(super) links: u8,
    pub(super) next_links: u8,
    pub(super) cache: Cache,
    pub(super) detail: Cache,
}

pub(super) fn node_size(node: &Node) -> Size {
    let metrics = size(node);
    Size::new(metrics.width + PIN_RADIUS * 2.0 + 2.0, metrics.height + 5.0)
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct WireShape {
    pub(super) from: Point,
    pub(super) to: Point,
    pub(super) color: Color,
}

impl WireShape {
    pub(super) fn resolve(graph: &Graph, link: Link) -> Result<(Self, usize, usize), GraphError> {
        let source = graph.node(link.from.node).ok_or(GraphError::MissingNode)?;
        let target = graph.node(link.to.node).ok_or(GraphError::MissingNode)?;
        let output = source
            .kind()
            .outputs()
            .iter()
            .position(|(pin, _)| *pin == link.from.pin)
            .ok_or(GraphError::InvalidPin)?;
        let input = target
            .kind()
            .inputs()
            .iter()
            .position(|(pin, _)| *pin == link.to.pin)
            .ok_or(GraphError::InvalidPin)?;
        let ty = graph.connection_type(link.from, link.to)?;
        Ok((
            Self {
                from: anchor(source, super::geometry::origin(source), true, output),
                to: anchor(target, super::geometry::origin(target), false, input),
                color: tint(ty),
            },
            output,
            input,
        ))
    }

    fn controls(self) -> (Point, Point) {
        let reach = self.reach();
        (
            Point::new(self.from.x + reach, self.from.y),
            Point::new(self.to.x - reach, self.to.y),
        )
    }

    pub(super) fn hit_distance(self, point: Point, radius: f32) -> Option<f32> {
        let bounds = self.bounds();
        if point.x < bounds.x - radius
            || point.x > bounds.x + bounds.width + radius
            || point.y < bounds.y - radius
            || point.y > bounds.y + bounds.height + radius
        {
            return None;
        }
        let (a, b) = self.controls();
        let mut previous = self.from;
        let mut closest = f32::INFINITY;
        for step in 1..=24 {
            let t = step as f32 / 24.0;
            let u = 1.0 - t;
            let cubic = |start: f32, control_a: f32, control_b: f32, end: f32| {
                u * u * u * start
                    + 3.0 * u * u * t * control_a
                    + 3.0 * u * t * t * control_b
                    + t * t * t * end
            };
            let next = Point::new(
                cubic(self.from.x, a.x, b.x, self.to.x),
                cubic(self.from.y, a.y, b.y, self.to.y),
            );
            let line = next - previous;
            let delta = point - previous;
            let length = line.x * line.x + line.y * line.y;
            let projection = if length > 0.0 {
                ((delta.x * line.x + delta.y * line.y) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let x = delta.x - line.x * projection;
            let y = delta.y - line.y * projection;
            closest = closest.min(x * x + y * y);
            previous = next;
        }
        (closest <= radius * radius).then_some(closest)
    }

    fn reach(self) -> f32 {
        ((self.to.x - self.from.x).abs() * 0.43).max(42.0)
    }

    pub(super) fn bounds(self) -> Rectangle {
        let reach = self.reach();
        Rectangle {
            x: self.from.x.min(self.to.x) - reach - WIRE_PADDING,
            y: self.from.y.min(self.to.y) - WIRE_PADDING,
            width: (self.from.x - self.to.x).abs() + 2.0 * reach + 2.0 * WIRE_PADDING,
            height: (self.from.y - self.to.y).abs() + 2.0 * WIRE_PADDING,
        }
    }

    pub(super) fn draw(self, frame: &mut Frame) {
        let bounds = self.bounds();
        let offset = Vector::new(bounds.x, bounds.y);
        let from = self.from - offset;
        let to = self.to - offset;
        let (a, b) = self.controls();
        let path = Path::new(|builder| {
            builder.move_to(from);
            builder.bezier_curve_to(a - offset, b - offset, to);
        });
        frame.stroke(
            &path,
            Stroke::default().with_color(self.color).with_width(2.0),
        );
    }
}

pub(super) fn header_color(kind: Kind) -> Color {
    match kind {
        Kind::Damage => Color::from_rgb8(87, 53, 59),
        Kind::Health => Color::from_rgb8(48, 70, 55),
        Kind::SetHealth | Kind::Death | Kind::Function => Color::from_rgb8(52, 71, 55),
        Kind::Subtract | Kind::Constant | Kind::Add | Kind::Multiply => {
            Color::from_rgb8(53, 62, 53)
        }
        Kind::Compare => Color::from_rgb8(55, 55, 55),
        Kind::Branch => Color::from_rgb8(57, 57, 57),
        Kind::Print => Color::from_rgb8(70, 64, 51),
        Kind::Boolean => Color::from_rgb8(71, 57, 53),
        Kind::Delay => Color::from_rgb8(71, 64, 53),
        Kind::Reroute => Color::from_rgb8(56, 56, 56),
        Kind::Macro => Color::from_rgb8(76, 65, 79),
    }
}

pub(super) fn comment_geometry(frame: &mut Frame, model: &CommentFrame) {
    let bounds = super::frames::frame_bounds(model.rect());
    let body = Path::rounded_rectangle(Point::ORIGIN, bounds.size(), 7.0.into());
    let border = Color::from_rgb8(93, 75, 52);
    frame.fill(&body, Color::from_rgb8(38, 35, 30).scale_alpha(0.45));
    let mut stroke = Stroke::default().with_color(border);
    stroke.line_dash.segments = &[5.0, 3.0];
    frame.stroke(&body, stroke);
    let header = Path::rounded_rectangle(Point::ORIGIN, Size::new(bounds.width, 30.0), 5.0.into());
    frame.fill(&header, Color::from_rgb8(50, 48, 42));
    frame.stroke(&header, Stroke::default().with_color(border));
    let mut title = String::from("▤  ");
    title.push_str(model.title());
    let title = fitted_title(title, bounds.width - 28.0, 12.0);
    label(
        frame,
        &title,
        Point::new(14.0, 7.0),
        12.0,
        Color::from_rgb8(208, 198, 180),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ellipsis_uses_complete_graphemes_and_measured_bounds() {
        for unit in ["W", "i", "e\u{301}", "漢", "👩‍💻"] {
            let title = unit.repeat(80);
            for (limit, size) in [(76.0, 13.0), (130.0, 12.0), (204.0, 13.0)] {
                let shown = fitted_title(title.clone(), limit, size);
                assert!(title_width(&shown, size) <= limit);
                if shown != title {
                    assert!(shown.ends_with('…'));
                    assert!(shown.trim_end_matches('…').replace(unit, "").is_empty());
                }
            }
        }
    }
}
