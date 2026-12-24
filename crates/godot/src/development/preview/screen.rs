//! The window of a preview. The stretch settings of the project are applied by the engine to
//! its root window when it starts; here the window is only given its size, and what the engine
//! made of it is told: the canvas the controls are anchored in and where it lands in the window.

use super::paint::color;
use godot::classes::{ProjectSettings, Window};
use godot::prelude::*;

/// The setting `name` of the project, with the override of this platform, when it is a `T`.
fn setting<T: FromGodot>(name: &str) -> Option<T> {
    let held = ProjectSettings::singleton().get_setting_with_override(name);
    held.try_to::<T>().ok()
}

fn pair(a: f32, b: f32) -> Variant {
    let mut held = VarArray::new();
    held.push(&a.to_variant());
    held.push(&b.to_variant());
    held.to_variant()
}

/// The window the project opens by itself: its override, else its viewport.
fn project_window() -> Variant {
    let side = |axis: &str| {
        let over: Option<i64> =
            setting(&["display/window/size/window_", axis, "_override"].concat());
        let base: Option<i64> = setting(&["display/window/size/viewport_", axis].concat());
        let held = over.filter(|held| *held > 0).or(base);
        held.map_or(0.0, |held| held as f32)
    };
    pair(side("width"), side("height"))
}

pub(super) fn told(root: &Gd<Window>) -> VarDictionary {
    let window = root.get_size();
    let canvas = root.get_visible_rect().size;
    let transform = root.get_final_transform();
    let clear: Option<Color> = setting("rendering/environment/defaults/default_clear_color");
    let clear = clear.map_or_else(|| color(Color::from_rgb(0.3, 0.3, 0.3)), color);
    let mut answer = VarDictionary::new();
    answer.set("window", &pair(window.x as f32, window.y as f32));
    answer.set("canvas", &pair(canvas.x, canvas.y));
    let scale = transform.scale();
    answer.set("scale", &pair(scale.x, scale.y));
    answer.set("offset", &pair(transform.origin.x, transform.origin.y));
    answer.set("clear", &clear);
    answer.set("project_window", &project_window());
    answer
}
