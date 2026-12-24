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

/// The bands a fading shadow is drawn as, at most this many.
const RINGS: f32 = 8.0;

/// One band of a shadow: how wide it is and how far its middle is from what casts it.
#[derive(Clone, Copy)]
pub(super) struct Ring {
    pub width: f32,
    pub middle: f32,
}

/// The bands that fade `size` out from `alpha` to nothing, as the shadow of a box fades.
pub(super) fn rings(size: f32, alpha: f32) -> impl Iterator<Item = (Ring, f32)> {
    let count = size.ceil().clamp(0.0, RINGS);
    let width = if count > 0.0 { size / count } else { 0.0 };
    (0..count as u8).map(move |at| {
        let middle = (f32::from(at) + 0.5) * width;
        (Ring { width, middle }, alpha * (1.0 - middle / size))
    })
}

/// Where a text is drawn again to go round its letters, one radius away.
const AROUND: [(f32, f32); 8] = [
    (-1.0, 0.0),
    (1.0, 0.0),
    (0.0, -1.0),
    (0.0, 1.0),
    (-0.7, -0.7),
    (0.7, -0.7),
    (-0.7, 0.7),
    (0.7, 0.7),
];

/// The box of a style: its shadow, its inside, and over them its border.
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
    if let Some(shadow) = held.shadow {
        let [x, y] = shadow.offset.map(|by| by as f32);
        let moved = Point::new(at.x + x * across, at.y + y * down);
        let under = Rectangle::new(moved, at.size());
        // The engine fills under the box only when it fills the box.
        if held.fill.is_some() {
            let path = Path::rounded_rectangle(under.position(), under.size(), radius(0.0));
            frame.fill(&path, color(shadow.color));
        }
        for (grown, alpha) in rings(shadow.size as f32 * least, shadow.color[3]) {
            let corner = Point::new(under.x - grown.middle, under.y - grown.middle);
            let size = Size::new(
                under.width + grown.middle * 2.0,
                under.height + grown.middle * 2.0,
            );
            let path = Path::rounded_rectangle(corner, size, radius(-grown.middle));
            let [r, g, b, _] = shadow.color;
            let stroke = Stroke::default()
                .with_color(Color { r, g, b, a: alpha })
                .with_width(grown.width);
            frame.stroke(&path, stroke);
        }
    }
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
    if let Some(shadow) = held.shadow {
        let [x, y] = shadow.offset.map(|by| by as f32 * down);
        let mut under = said.clone();
        under.position = Point::new(said.position.x + x, said.position.y + y);
        under.color = color(shadow.color);
        rimmed(frame, &under, shadow.size as f32 * down / 2.0);
        frame.fill_text(under);
    }
    if let Some(outline) = held.outline {
        let mut round = said.clone();
        round.color = color(outline.color);
        rimmed(frame, &round, outline.size as f32 * down / 2.0);
    }
    frame.fill_text(said);
}

/// `said` drawn all round its place, `by` away: what stands for an outline of its letters.
fn rimmed(frame: &mut Frame, said: &canvas::Text, by: f32) {
    if by <= 0.0 {
        return;
    }
    for (x, y) in AROUND {
        let mut moved = said.clone();
        moved.position = Point::new(said.position.x + x * by, said.position.y + y * by);
        frame.fill_text(moved);
    }
}
