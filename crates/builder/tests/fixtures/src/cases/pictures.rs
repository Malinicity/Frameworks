//! What a picture a game wrote holds: see `engine/pictures.rs`.

use crate::ops::text;
use crate::{Scenario, fixed, say};
use godot::classes::Image;

/// The size of the picture at `path`, then the color of its middle and of a
/// corner.
pub(super) fn pixels(path: &str) -> Box<dyn Scenario> {
    let Some(image) = Image::load_from_file(path) else {
        say(&[text("PIXELS none")]);
        return super::finished();
    };
    let size = image.get_size();
    let color = |x: i32, y: i32| {
        let held = image.get_pixel(x, y);
        let parts = [held.r, held.g, held.b].map(|part| fixed(part, 1));
        parts.join(",")
    };
    let said = [
        "PIXELS ",
        &size.x.to_string(),
        "x",
        &size.y.to_string(),
        " middle ",
        &color(size.x / 2, size.y / 2),
        " corner ",
        &color(4, 4),
    ];
    say(&[text(&said.concat())]);
    super::finished()
}
