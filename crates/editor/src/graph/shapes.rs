use super::geometry::{anchor, size};
use crate::theme;
use iced::widget::canvas::{self, Cache, Frame, Path, Stroke};
use iced::{Color, Point, Rectangle, Size, Vector};
use visual::graph::{Kind, Node, Revision, ValueType};

pub(super) const PIN_RADIUS: f32 = 4.5;
const WIRE_PADDING: f32 = 4.0;

pub(super) fn tint(ty: ValueType) -> Color {
    match ty {
        ValueType::Execution => theme::TEXT,
        ValueType::Float => theme::DATA,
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

pub(super) fn node_geometry(frame: &mut Frame, node: &Node) {
    let point = Point::new(PIN_RADIUS, 0.0);
    let metrics = size(node);
    let body = Path::rounded_rectangle(point, metrics, 7.0.into());
    frame.fill(
        &Path::rounded_rectangle(point + Vector::new(2.0, 4.0), metrics, 7.0.into()),
        Color::BLACK.scale_alpha(0.55),
    );
    frame.fill(&body, theme::NODE);
    frame.stroke(&body, Stroke::default().with_color(theme::NODE_BORDER));
    let header = match node.kind() {
        Kind::Damage => Color::from_rgb(0.341, 0.208, 0.231),
        Kind::Health | Kind::SetHealth => Color::from_rgb(0.204, 0.278, 0.216),
        Kind::Subtract => Color::from_rgb(0.208, 0.243, 0.208),
        _ => Color::from_rgb(0.224, 0.224, 0.224),
    };
    frame.fill(
        &Path::rounded_rectangle(
            Point::new(point.x + 2.0, 2.0),
            Size::new(metrics.width - 4.0, 29.0),
            4.0.into(),
        ),
        header,
    );
    label(
        frame,
        node.title(),
        Point::new(point.x + 12.0, 7.0),
        13.0,
        theme::TEXT,
    );
    for (output, pins) in [(false, node.kind().inputs()), (true, node.kind().outputs())] {
        for (index, (pin, ty)) in pins.iter().enumerate() {
            let point = anchor(node, point, output, index);
            if *ty == ValueType::Execution {
                frame.fill(
                    &Path::new(|path| {
                        path.move_to(Point::new(point.x - 5.0, point.y - 5.0));
                        path.line_to(Point::new(point.x + 5.0, point.y));
                        path.line_to(Point::new(point.x - 5.0, point.y + 5.0));
                        path.close();
                    }),
                    tint(*ty),
                );
            } else {
                frame.fill(&Path::circle(point, PIN_RADIUS), tint(*ty));
            }
            let position = Point::new(
                if output { point.x - 13.0 } else { point.x + 13.0 },
                point.y - 7.0,
            );
            frame.fill_text(canvas::Text {
                content: pin.label().to_owned(),
                position,
                size: 11.5.into(),
                color: theme::TEXT,
                align_x: if output {
                    iced::advanced::text::Alignment::Right
                } else {
                    iced::advanced::text::Alignment::Left
                },
                ..Default::default()
            });
            if *ty != ValueType::Execution {
                label(
                    frame,
                    ty.label(),
                    Point::new(
                        if output { point.x - 90.0 } else { point.x + 64.0 },
                        point.y - 6.0,
                    ),
                    9.0,
                    tint(*ty),
                );
            }
        }
    }
}

pub(super) struct NodePaint {
    // Derived presentation cache key, never consulted by domain admission.
    pub(super) appearance: Revision,
    pub(super) cache: Cache,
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
    fn reach(self) -> f32 {
        ((self.to.x - self.from.x).abs() * 0.5).max(40.0)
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
