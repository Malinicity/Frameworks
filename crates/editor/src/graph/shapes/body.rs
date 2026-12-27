//! What gives a node its body: the soft shadow under it and its header.

use crate::graph::geometry::{CORNER_RADIUS, SHADOW_BLUR, SHADOW_OFFSET};
use iced::widget::canvas::gradient::Linear;
use iced::widget::canvas::{Frame, Path};
use iced::{Color, Point, Shadow};

/// How tall the header of a node is.
const HEADER: f32 = 29.0;

/// The shadow under a node, of which `count` lie on the same place: together
/// they are as dark as that many, one over the other.
pub(in crate::graph) fn shadow(count: u8) -> Shadow {
    Shadow {
        color: Color::BLACK.scale_alpha(1.0 - 0.15_f32.powi(i32::from(count))),
        offset: SHADOW_OFFSET,
        blur_radius: SHADOW_BLUR,
    }
}

fn toward(color: Color, other: Color, share: f32) -> Color {
    let at = |from: f32, to: f32| from + (to - from) * share;
    Color::from_rgb(
        at(color.r, other.r),
        at(color.g, other.g),
        at(color.b, other.b),
    )
}

/// A header from its left to its right.
fn header_shades(color: Color) -> [Color; 3] {
    [
        toward(color, Color::WHITE, 0.12),
        color,
        toward(color, Color::BLACK, 0.22),
    ]
}

/// The header of the node at `at`: its color from light to dark, with a gloss
/// on its upper half.
pub(super) fn header(frame: &mut Frame, at: Point, width: f32, color: Color, opacity: f32) {
    let right = at.x + width;
    let path = Path::new(|path| {
        path.move_to(Point::new(at.x + CORNER_RADIUS, at.y));
        path.line_to(Point::new(right - CORNER_RADIUS, at.y));
        path.quadratic_curve_to(
            Point::new(right, at.y),
            Point::new(right, at.y + CORNER_RADIUS),
        );
        path.line_to(Point::new(right, at.y + HEADER));
        path.line_to(Point::new(at.x, at.y + HEADER));
        path.line_to(Point::new(at.x, at.y + CORNER_RADIUS));
        path.quadratic_curve_to(at, Point::new(at.x + CORNER_RADIUS, at.y));
        path.close();
    });
    let [light, plain, dark] = header_shades(color).map(|shade| shade.scale_alpha(opacity));
    let across = Linear::new(at, Point::new(right, at.y))
        .add_stop(0.0, light)
        .add_stop(0.55, plain)
        .add_stop(1.0, dark);
    frame.fill(&path, across);
    let gloss = Linear::new(at, Point::new(at.x, at.y + HEADER))
        .add_stop(0.0, Color::WHITE.scale_alpha(0.08 * opacity))
        .add_stop(0.5, Color::TRANSPARENT)
        .add_stop(1.0, Color::TRANSPARENT);
    frame.fill(&path, gloss);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::shapes::header_color;
    use crate::theme;
    use visual::graph::Kind;

    #[test]
    fn a_header_fades_from_light_to_dark_and_keeps_its_title_readable() {
        let text = theme::colors().text.relative_luminance();
        for kind in Kind::ALL {
            let shades = header_shades(header_color(kind));
            let [left, middle, right] = shades.map(Color::relative_luminance);
            assert!(left > middle && middle > right, "{shades:?}");
            assert!((text + 0.05) / (left + 0.05) >= 4.5, "{shades:?}");
        }
    }

    #[test]
    fn a_node_casts_a_soft_shadow_darker_when_several_lie_on_top() {
        let (one, three) = (shadow(1), shadow(3));
        assert!(one.blur_radius >= 8.0);
        assert!(one.color.a < three.color.a && three.color.a <= 1.0);
        assert_eq!(one.blur_radius, three.blur_radius);
    }
}
