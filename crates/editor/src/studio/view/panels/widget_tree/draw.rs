//! What a control draws of itself, with the values Godot took from its themes. Nothing here
//! chooses a color, a width or a size.

use super::mapping::Mapping;
use builder::{Along, PaintBox, PaintText, Rgba};
use iced::alignment::Vertical;
use iced::border::Radius;
use iced::widget::canvas::{self, Frame, Path, Stroke};
use iced::widget::text::Alignment;
use iced::{Color, Font, Pixels, Point, Rectangle, Size};

pub(super) fn color([r, g, b, a]: Rgba) -> Color {
    Color { r, g, b, a }
}

fn filled(frame: &mut Frame, at: Rectangle, fill: Color) {
    if at.width > 0.0 && at.height > 0.0 {
        frame.fill_rectangle(at.position(), at.size(), fill);
    }
}

/// The box of a style: its inside, and over it its border.
pub(super) fn boxed(frame: &mut Frame, held: &PaintBox, mapping: Mapping) {
    let at = mapping.panel(held.rect);
    if at.width <= 0.0 || at.height <= 0.0 {
        return;
    }
    let [across, down] = mapping.scale();
    let least = across.min(down);
    let round = held.radius.map(|radius| radius as f32 * least);
    let rounded = round.iter().any(|radius| *radius > 0.0);
    let radius = |less: f32| {
        let [top_left, top_right, bottom_right, bottom_left] =
            round.map(|radius| (radius - less).max(0.0));
        Radius {
            top_left,
            top_right,
            bottom_right,
            bottom_left,
        }
    };
    if let Some(fill) = held.fill {
        if rounded {
            let path = Path::rounded_rectangle(at.position(), at.size(), radius(0.0));
            frame.fill(&path, color(fill));
        } else {
            filled(frame, at, color(fill));
        }
    }
    let [left, top, right, bottom] = held.border.map(|width| width as f32);
    if left + top + right + bottom <= 0.0 {
        return;
    }
    let border = color(held.border_color);
    if rounded && left == top && left == right && left == bottom {
        let width = left * least;
        let inset = width / 2.0;
        let corner = Point::new(at.x + inset, at.y + inset);
        let size = Size::new((at.width - width).max(0.0), (at.height - width).max(0.0));
        let path = Path::rounded_rectangle(corner, size, radius(inset));
        let stroke = Stroke::default().with_color(border).with_width(width);
        frame.stroke(&path, stroke);
        return;
    }
    let (left, right) = (left * across, right * across);
    let (top, bottom) = (top * down, bottom * down);
    let side = |x, y, width, height| Rectangle::new(Point::new(x, y), Size::new(width, height));
    let inner = at.height - top - bottom;
    for band in [
        side(at.x, at.y, at.width, top),
        side(at.x, at.y + at.height - bottom, at.width, bottom),
        side(at.x, at.y + top, left, inner),
        side(at.x + at.width - right, at.y + top, right, inner),
    ] {
        filled(frame, band, border);
    }
}

/// A text in the room its style leaves it, in its theme's font, or in the editor's when there
/// is none to draw it with.
pub(super) fn said(frame: &mut Frame, held: &PaintText, font: Option<Font>, mapping: Mapping) {
    let area = mapping.panel(held.area);
    let [_, down] = mapping.scale();
    let (x, align_x) = match held.horizontal {
        Along::Start => (area.x, Alignment::Left),
        Along::Center => (area.center_x(), Alignment::Center),
        Along::End => (area.x + area.width, Alignment::Right),
    };
    let (y, align_y) = match held.vertical {
        Along::Start => (area.y, Vertical::Top),
        Along::Center => (area.center_y(), Vertical::Center),
        Along::End => (area.y + area.height, Vertical::Bottom),
    };
    let mut said = canvas::Text {
        content: held.text.clone(),
        position: Point::new(x, y),
        max_width: if held.wrap { area.width } else { f32::INFINITY },
        color: color(held.color),
        size: Pixels(held.size as f32 * down),
        align_x,
        align_y,
        ..Default::default()
    };
    if let Some(font) = font {
        said.font = font;
    }
    frame.fill_text(said);
}
