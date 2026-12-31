//! A picture or a font given from the disk: the scene holds what is in it, and no file of the
//! project is made. One file named twice in a request is one resource.

use super::super::local::pixels;
use super::super::{Scene, Stop, refuse};
use godot::classes::{FontFile, Image, Resource};
use godot::global::Error;
use godot::prelude::*;

pub(super) fn resource(scene: &Scene, path: &str) -> Result<Gd<Resource>, Stop> {
    let known = scene.read.borrow();
    if let Some((_, held)) = known.iter().find(|(from, _)| from == path) {
        return Ok(held.clone());
    }
    drop(known);
    let bad = || refuse("not_a_resource", "path", path);
    let ending = path.rsplit_once('.').map_or("", |(_, held)| held);
    let made: Gd<Resource> = if ["ttf", "otf", "woff", "woff2"]
        .iter()
        .any(|held| held.eq_ignore_ascii_case(ending))
    {
        let mut font = FontFile::new_gd();
        if font.load_dynamic_font(path) != Error::OK {
            return Err(bad());
        }
        font.upcast()
    } else {
        let mut image = Image::load_from_file(path).ok_or_else(bad)?;
        // As an imported picture has them, so that one seen far away does not shimmer.
        if image.generate_mipmaps() != Error::OK {
            return Err(bad());
        }
        pixels(&image).ok_or_else(bad)?.upcast()
    };
    scene
        .read
        .borrow_mut()
        .push((path.to_owned(), made.clone()));
    Ok(made)
}
