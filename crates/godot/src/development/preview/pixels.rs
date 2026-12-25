//! What the engine drew of a layout: the canvas as it shows it, with the textures, icons, style
//! boxes, shadows and outlines of the themes. It is written raw, rows from the top, four bytes a
//! pixel, red first. A headless run draws nothing.

use godot::classes::file_access::ModeFlags;
use godot::classes::image::Format;
use godot::classes::{DisplayServer, FileAccess, RenderingServer, Window};
use godot::prelude::*;

const FILE: &str = "res://frameworks_pixels.rgba";

/// Write the picture of `window` and return its width and height; `None` when there is none.
pub(super) fn capture(window: &Gd<Window>) -> Result<Option<VarArray>, String> {
    if DisplayServer::singleton().get_name() == "headless" {
        return Ok(None);
    }
    // The frame that shows the controls where they are now told to be.
    RenderingServer::singleton()
        .force_draw_ex()
        .swap_buffers(false)
        .done();
    let image = window.get_texture().and_then(|held| held.get_image());
    let Some(mut image) = image else {
        return Ok(None);
    };
    image.convert(Format::RGBA8);
    let written = FileAccess::open(FILE, ModeFlags::WRITE)
        .is_some_and(|mut file| file.store_buffer(&image.get_data()));
    if !written {
        return Err(String::from("Preview cannot write its picture"));
    }
    let mut size = VarArray::new();
    size.push(&image.get_width().to_variant());
    size.push(&image.get_height().to_variant());
    Ok(Some(size))
}
