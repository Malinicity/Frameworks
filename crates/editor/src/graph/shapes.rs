use super::geometry::{
    CORNER_RADIUS, EXEC_PIN_HALF, PIN_RADIUS, SHADOW_OFFSET, anchor, bounds as layout_bounds,
    paint_bounds, size,
};
use crate::theme;
use iced::advanced::text::{self, Paragraph as _};
use iced::widget::canvas::{self, Cache, Frame, Path, Stroke};
use iced::{Color, Point, Size, Vector};
use visual::graph::{CommentFrame, DataType, Flow, Kind, Node, Revision, ValueType};

mod defaults;
mod wire;

pub(super) use wire::WireShape;

pub(crate) fn tint(ty: ValueType) -> Color {
    match ty {
        ValueType::Execution => Color::from_rgb8(224, 222, 216),
        ValueType::FLOAT => theme::colors().data,
        ValueType::INTEGER => theme::colors().green,
        ValueType::BOOLEAN => theme::colors().red,
        ValueType::TEXT => theme::colors().accent,
        ValueType::Data(DataType::Struct(_)) => Color::from_rgb8(86, 156, 214),
        ValueType::Data(DataType::Enum(_)) => Color::from_rgb8(52, 168, 138),
        ValueType::Data(DataType::Object(_)) => Color::from_rgb8(72, 132, 200),
        ValueType::Data(_) => Color::from_rgb8(190, 140, 84),
        ValueType::Unknown => theme::colors().muted,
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

/// Where the type of an input starts, relative to its pin.
fn input_type_offset(label: &str) -> f32 {
    17.0 + title_width(label, 11.5)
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

/// The bit of one pin in a mask of connected pins. Each side owns 64 bits,
/// more than any admitted contract presents.
pub(super) fn pin_bit(output: bool, index: usize) -> u128 {
    1 << (index + if output { 64 } else { 0 })
}

pub(super) fn node_geometry(frame: &mut Frame, node: &Node, paint: &NodePaint, detail: Detail) {
    let opacity = if node.properties().enabled { 1.0 } else { 0.45 };
    let (body_box, paint_box) = (layout_bounds(node), paint_bounds(node));
    let point = Point::new(body_box.x - paint_box.x, body_box.y - paint_box.y);
    let metrics = size(node);
    let body = Path::rounded_rectangle(point, metrics, CORNER_RADIUS.into());
    frame.fill(
        &Path::rounded_rectangle(point + SHADOW_OFFSET, metrics, CORNER_RADIUS.into()),
        Color::BLACK.scale_alpha(shadow_alpha(paint.shadows)),
    );
    frame.fill(&body, theme::colors().node.scale_alpha(opacity));
    frame.stroke(
        &body,
        Stroke::default().with_color(theme::colors().node_border.scale_alpha(opacity)),
    );
    frame.fill(
        &Path::new(|path| {
            path.move_to(Point::new(point.x + 7.0, point.y));
            path.line_to(Point::new(point.x + metrics.width - 7.0, point.y));
            path.quadratic_curve_to(
                Point::new(point.x + metrics.width, point.y),
                Point::new(point.x + metrics.width, point.y + 7.0),
            );
            path.line_to(Point::new(point.x + metrics.width, point.y + 29.0));
            path.line_to(Point::new(point.x, point.y + 29.0));
            path.line_to(Point::new(point.x, point.y + 7.0));
            path.quadratic_curve_to(point, Point::new(point.x + 7.0, point.y));
            path.close();
        }),
        header_color(node.kind()).scale_alpha(opacity),
    );
    if node.properties().breakpoint {
        let dot = Path::circle(point + Vector::new(1.0, 5.0), 5.0);
        frame.fill(&dot, theme::colors().red);
        frame.stroke(&dot, Stroke::default().with_color(Color::WHITE));
    }
    let text = detail != Detail::Bare;
    let mut title = String::new();
    title.push_str(match node.kind() {
        Kind::Damage => "◇ ",
        Kind::Health
        | Kind::SetHealth
        | Kind::Death
        | Kind::Constant
        | Kind::Multiply
        | Kind::Function
        | Kind::Call(_)
        | Kind::Parent(_)
        | Kind::Entry(_)
        | Kind::Return(_) => "ƒ ",
        Kind::Subtract | Kind::SubtractInteger => "− ",
        Kind::Add | Kind::AddInteger => "+ ",
        _ => "",
    });
    title.push_str(node.title());
    if text {
        let title = fitted_title(title, metrics.width - 24.0, 13.0);
        label(
            frame,
            &title,
            Point::new(point.x + 12.0, point.y + 7.0),
            13.0,
            theme::colors().text.scale_alpha(opacity),
        );
    }
    if let Some(literal) = node.literal().filter(|_| text) {
        let room = (metrics.width - 112.0).max(24.0);
        label(
            frame,
            &fitted_title(literal.brief(), room, defaults::SIZE),
            Point::new(point.x + 12.0, point.y + 39.0),
            defaults::SIZE,
            theme::colors().muted.scale_alpha(opacity),
        );
    }
    for (output, pins) in [(false, node.inputs()), (true, node.outputs())] {
        for (index, spec) in pins.iter().enumerate() {
            let ty = &spec.ty;
            let point = anchor(node, point, output, index);
            let linked = paint.links & pin_bit(output, index) != 0;
            let pin_shape = if *ty == ValueType::Execution {
                Path::new(|path| {
                    path.move_to(Point::new(point.x - EXEC_PIN_HALF, point.y - EXEC_PIN_HALF));
                    path.line_to(Point::new(point.x + EXEC_PIN_HALF, point.y));
                    path.line_to(Point::new(point.x - EXEC_PIN_HALF, point.y + EXEC_PIN_HALF));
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
                    theme::colors().node.scale_alpha(opacity)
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
            if !text {
                continue;
            }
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
                content: spec.label().to_owned(),
                position,
                size: 11.5.into(),
                color: theme::colors().text.scale_alpha(opacity),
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
                            point.x + input_type_offset(spec.label())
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
                let value = (!output && !linked && detail == Detail::Full)
                    .then(|| defaults::right_edge(node, index, metrics.width))
                    .flatten();
                if let (Some(right), Some(content)) = (value, defaults::text(*ty)) {
                    frame.fill_text(canvas::Text {
                        content: content.to_owned(),
                        position: Point::new(point.x + right, point.y - 5.0),
                        size: defaults::SIZE.into(),
                        color: theme::colors().muted.scale_alpha(opacity),
                        align_x: iced::advanced::text::Alignment::Right,
                        ..Default::default()
                    });
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Detail {
    /// Meshes only, for a node whose text an opaque body covers completely.
    Bare,
    Plain,
    Full,
}

pub(super) struct NodePaint {
    // Derived presentation cache key, never consulted by domain admission.
    pub(super) appearance: Revision,
    pub(super) links: u128,
    pub(super) next_links: u128,
    /// Coincident projections represented by this one, itself included.
    pub(super) shadows: u8,
    pub(super) next_shadows: u8,
    pub(super) bare: Cache,
    pub(super) plain: Cache,
    pub(super) full: Cache,
}

impl NodePaint {
    pub(super) fn new(appearance: Revision, group: canvas::Group) -> Self {
        Self {
            appearance,
            links: 0,
            next_links: 0,
            shadows: 1,
            next_shadows: 1,
            bare: Cache::with_group(group),
            plain: Cache::with_group(group),
            full: Cache::with_group(group),
        }
    }

    pub(super) fn cache(&self, detail: Detail) -> &Cache {
        match detail {
            Detail::Bare => &self.bare,
            Detail::Plain => &self.plain,
            Detail::Full => &self.full,
        }
    }

    pub(super) fn clear(&mut self) {
        self.bare.clear();
        self.plain.clear();
        self.full.clear();
    }
}

// Source-over composition of `count` identical shadows.
fn shadow_alpha(count: u8) -> f32 {
    1.0 - 0.45_f32.powi(i32::from(count))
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
        Kind::Delay | Kind::CancelWaits => Color::from_rgb8(71, 64, 53),
        Kind::Compose(_) | Kind::Decompose(_) | Kind::Operate(..) => Color::from_rgb8(53, 62, 53),
        Kind::Not | Kind::And | Kind::Or | Kind::Select(_) | Kind::Same(_) | Kind::Relate(..) => {
            Color::from_rgb8(55, 55, 55)
        }
        Kind::Reroute | Kind::Relay(_) => Color::from_rgb8(56, 56, 56),
        Kind::Macro => Color::from_rgb8(76, 65, 79),
        Kind::Literal(DataType::Boolean) => Color::from_rgb8(71, 57, 53),
        Kind::Literal(DataType::Text) => Color::from_rgb8(70, 64, 51),
        Kind::Literal(_)
        | Kind::AddInteger
        | Kind::SubtractInteger
        | Kind::MultiplyInteger
        | Kind::DivideInteger
        | Kind::RemainderInteger
        | Kind::Divide
        | Kind::Remainder
        | Kind::DivideOrInteger
        | Kind::DivideOr
        | Kind::Truncate
        | Kind::Floor
        | Kind::Ceiling
        | Kind::Round
        | Kind::ToFloat => Color::from_rgb8(53, 62, 53),
        Kind::Get(_) => Color::from_rgb8(48, 70, 55),
        Kind::Set(_) | Kind::Call(_) | Kind::Parent(_) | Kind::Refer(_) | Kind::Reference(_) => {
            Color::from_rgb8(52, 71, 55)
        }
        Kind::Entry(_) | Kind::Return(_) | Kind::Handler(_) => Color::from_rgb8(87, 53, 59),
        Kind::Await(_) => Color::from_rgb8(71, 64, 53),
        Kind::Emit(_) | Kind::Listen(_) | Kind::Send(..) => Color::from_rgb8(52, 71, 55),
        Kind::Make(_) | Kind::Break(_) | Kind::Field(_) | Kind::With(_) => {
            Color::from_rgb8(46, 62, 78)
        }
        Kind::Row(_) | Kind::Rows(_) => Color::from_rgb8(46, 62, 78),
        Kind::Timeline(_) => Color::from_rgb8(71, 64, 53),
        Kind::Switch(_) | Kind::Equal(_) => Color::from_rgb8(44, 68, 62),
        Kind::Unknown(_) => Color::from_rgb8(78, 52, 46),
        Kind::Collection(..) | Kind::Gather(..) | Kind::Several(_) => Color::from_rgb8(72, 61, 46),
        Kind::Service(service, _) => match service.category() {
            "Debug" => Color::from_rgb8(70, 64, 51),
            _ => Color::from_rgb8(52, 71, 55),
        },
        Kind::Flow(Flow::Retrigger) => Color::from_rgb8(71, 64, 53),
        Kind::Flow(Flow::Assert | Flow::Fail) => Color::from_rgb8(70, 64, 51),
        Kind::Merge | Kind::Flow(_) => Color::from_rgb8(57, 57, 57),
        Kind::Expand(_) | Kind::Inputs(_) | Kind::Outputs(_) => Color::from_rgb8(76, 65, 79),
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
    fn the_type_of_an_input_starts_after_its_measured_name() {
        for name in [
            "Message",
            "amount",
            "Condition",
            "remaining",
            "health",
            "MMMM",
            "info",
        ] {
            let end = 13.0 + title_width(name, 11.5);
            let start = input_type_offset(name);
            assert!(start >= end + 2.0, "{name}: ends at {end}, type at {start}");
        }
    }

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
