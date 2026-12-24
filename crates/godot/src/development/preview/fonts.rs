//! The font files the texts of a layout are drawn with. Each is written into the preview's own
//! project, for the application to load it or to say that it cannot.

use godot::classes::file_access::ModeFlags;
use godot::classes::text_server::SpacingType;
use godot::classes::{FileAccess, Font, FontFile, FontVariation, ThemeDb};
use godot::prelude::*;

/// The files are numbered from zero, in the order of their names in the answer.
const FILE: &str = "res://frameworks_font_";

const SPACINGS: [SpacingType; 4] = [
    SpacingType::GLYPH,
    SpacingType::SPACE,
    SpacingType::TOP,
    SpacingType::BOTTOM,
];

/// How a text of the engine can be drawn elsewhere.
pub(super) enum Face {
    /// The font the engine draws with when none is chosen.
    Own,
    /// It is the file of this number, changed by a variation when `varied`.
    File { number: usize, varied: bool },
    /// It has no file that could be loaded.
    Fileless,
}

#[derive(Default)]
pub(super) struct Fonts {
    held: Vec<(InstanceId, String, PackedByteArray)>,
}

fn varies(font: &Gd<FontVariation>) -> bool {
    font.get_variation_embolden() != 0.0
        || font.get_variation_transform() != Transform2D::IDENTITY
        || !font.get_variation_opentype().is_empty()
        || SPACINGS.iter().any(|side| font.get_spacing(*side) != 0)
}

impl Fonts {
    pub(super) fn face(&mut self, font: &Gd<Font>) -> Face {
        // A font the project chose for every control is the fallback too, and has a path.
        let own = ThemeDb::singleton().get_fallback_font();
        if own.is_some_and(|own| own.instance_id() == font.instance_id())
            && font.get_path().is_empty()
        {
            return Face::Own;
        }
        let (file, varied) = match font.clone().try_cast::<FontVariation>() {
            Ok(variation) => {
                let base = variation.get_base_font();
                (
                    base.and_then(|base| base.try_cast::<FontFile>().ok()),
                    varies(&variation),
                )
            }
            Err(other) => (other.try_cast::<FontFile>().ok(), false),
        };
        let Some(file) = file else {
            return Face::Fileless;
        };
        let id = file.instance_id();
        if let Some(number) = self.held.iter().position(|held| held.0 == id) {
            return Face::File { number, varied };
        }
        // A font drawn from a picture has none.
        let data = file.get_data();
        if data.is_empty() {
            return Face::Fileless;
        }
        let name = file.get_font_name().to_string();
        self.held.push((id, name, data));
        Face::File {
            number: self.held.len().saturating_sub(1),
            varied,
        }
    }

    /// Write each file, and return their names in the order of their numbers.
    pub(super) fn write(&self) -> Result<VarArray, String> {
        let mut names = VarArray::new();
        for (number, (_, name, data)) in self.held.iter().enumerate() {
            let path = [FILE, &number.to_string()].concat();
            let written = FileAccess::open(&path, ModeFlags::WRITE)
                .is_some_and(|mut file| file.store_buffer(data));
            if !written {
                return Err(["Preview cannot write the font ", name].concat());
            }
            names.push(&name.to_variant());
        }
        Ok(names)
    }
}
