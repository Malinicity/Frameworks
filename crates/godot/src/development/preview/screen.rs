//! The window of a preview. The stretch settings of the project are applied by the engine to
//! its root window when it starts. A view is a window inside that one, so it has the size asked
//! whatever the window system gives the root, and treats its canvas as the root does. What the
//! engine made of it is told: the canvas the controls are anchored in and where it lands in it.

use super::paint::color;
use godot::classes::window::{ContentScaleMode, Flags};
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

/// A window of `size` to hold a view, inside `root`.
pub(super) fn window(root: &mut Gd<Window>, size: Vector2i) -> Gd<Window> {
    root.set_embedding_subwindows(true);
    let mut window = Window::new_alloc();
    window.set_flag(Flags::BORDERLESS, true);
    window.set_size(size);
    window.set_content_scale_size(root.get_content_scale_size());
    window.set_content_scale_mode(root.get_content_scale_mode());
    window.set_content_scale_aspect(root.get_content_scale_aspect());
    window.set_content_scale_stretch(root.get_content_scale_stretch());
    window.set_content_scale_factor(root.get_content_scale_factor());
    window.set_default_canvas_item_texture_filter(root.get_default_canvas_item_texture_filter());
    window.set_default_canvas_item_texture_repeat(root.get_default_canvas_item_texture_repeat());
    window.set_msaa_2d(root.get_msaa_2d());
    window.set_use_hdr_2d(root.is_using_hdr_2d());
    window.set_transparent_background(root.has_transparent_background());
    window.set_snap_2d_transforms_to_pixel(root.is_snap_2d_transforms_to_pixel_enabled());
    window.set_snap_2d_vertices_to_pixel(root.is_snap_2d_vertices_to_pixel_enabled());
    window.set_snap_controls_to_pixels(root.is_snap_controls_to_pixels_enabled());
    // What is inside the root is drawn at its scale, so it keeps none of its own.
    root.set_content_scale_mode(ContentScaleMode::DISABLED);
    root.set_content_scale_factor(1.0);
    window
}
