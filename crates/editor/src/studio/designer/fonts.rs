//! The font files of the user's project the preview draws text with. Each one is given to Iced
//! once, and is then known by the family, weight, stretch and style its file says.

use builder::PreviewFont;
use iced::Font;
use iced::advanced::graphics::text::{cosmic_text::fontdb, font_system};
use iced::font::{Family, Stretch, Style, Weight};
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Mutex;

/// A font of a picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Typeface {
    /// The family the engine reads in the file.
    pub name: String,
    /// What Iced draws it with; `None` when it cannot load the file.
    pub font: Option<Font>,
}

/// What each file was loaded as, by its length and the hash of its bytes: Iced keeps what it is
/// given until the application ends, and so does the name of its family.
static LOADED: Mutex<BTreeMap<(usize, u64), Option<Font>>> = Mutex::new(BTreeMap::new());

pub(super) fn load(held: &PreviewFont) -> Typeface {
    let mut hasher = DefaultHasher::new();
    held.data.hash(&mut hasher);
    let key = (held.data.len(), hasher.finish());
    // A map is whole after any panic that held it.
    let mut loaded = match LOADED.lock() {
        Ok(loaded) => loaded,
        Err(poisoned) => poisoned.into_inner(),
    };
    let font = *loaded.entry(key).or_insert_with(|| given(&held.data));
    Typeface {
        name: held.name.clone(),
        font,
    }
}

fn given(data: &[u8]) -> Option<Font> {
    let mut system = font_system().write().ok()?;
    let known: Vec<fontdb::ID> = system.raw().db().faces().map(|face| face.id).collect();
    system.load_font(Cow::Owned(data.to_vec()));
    let mut faces = system.raw().db().faces();
    let face = faces.find(|face| !known.contains(&face.id))?;
    let (family, _) = face.families.first()?;
    Some(Font {
        family: Family::Name(Box::leak(family.clone().into_boxed_str())),
        weight: weight(face.weight.0),
        stretch: stretch(face.stretch),
        style: match face.style {
            fontdb::Style::Normal => Style::Normal,
            fontdb::Style::Italic => Style::Italic,
            fontdb::Style::Oblique => Style::Oblique,
        },
    })
}

const fn weight(held: u16) -> Weight {
    match held {
        0..150 => Weight::Thin,
        150..250 => Weight::ExtraLight,
        250..350 => Weight::Light,
        350..450 => Weight::Normal,
        450..550 => Weight::Medium,
        550..650 => Weight::Semibold,
        650..750 => Weight::Bold,
        750..850 => Weight::ExtraBold,
        _ => Weight::Black,
    }
}

const fn stretch(held: fontdb::Stretch) -> Stretch {
    match held {
        fontdb::Stretch::UltraCondensed => Stretch::UltraCondensed,
        fontdb::Stretch::ExtraCondensed => Stretch::ExtraCondensed,
        fontdb::Stretch::Condensed => Stretch::Condensed,
        fontdb::Stretch::SemiCondensed => Stretch::SemiCondensed,
        fontdb::Stretch::Normal => Stretch::Normal,
        fontdb::Stretch::SemiExpanded => Stretch::SemiExpanded,
        fontdb::Stretch::Expanded => Stretch::Expanded,
        fontdb::Stretch::ExtraExpanded => Stretch::ExtraExpanded,
        fontdb::Stretch::UltraExpanded => Stretch::UltraExpanded,
    }
}

#[cfg(test)]
mod tests {
    use super::{PreviewFont, load};
    use iced::advanced::graphics::text::{cosmic_text::fontdb, font_system};
    use iced::font::{Family, Weight};

    /// The bytes and family of a bold font the system has installed: the first
    /// face of its file, so that it is the one `load` reads.
    fn system_bold() -> Option<(Vec<u8>, String)> {
        let mut system = font_system().write().ok()?;
        let db = system.raw().db();
        db.faces()
            .filter(|face| {
                face.weight == fontdb::Weight::BOLD
                    && face.index == 0
                    && !matches!(face.source, fontdb::Source::Binary(_))
            })
            .find_map(|face| {
                let (family, _) = face.families.first()?;
                let data = db.with_face_data(face.id, |data, _| data.to_vec())?;
                Some((data, family.clone()))
            })
    }

    fn file(data: Vec<u8>) -> PreviewFont {
        PreviewFont {
            name: String::from("held"),
            data: data.into(),
        }
    }

    #[test]
    fn a_font_file_is_drawn_by_its_family_and_what_is_none_is_not() -> Result<(), &'static str> {
        let (data, expected) = system_bold()
            .ok_or("no bold system font in the font database: install one to run this test")?;
        let bold = file(data);
        let first = load(&bold).font;
        let drawn = first.and_then(|font| match font.family {
            Family::Name(name) => Some((name, font.weight)),
            _ => None,
        });
        assert_eq!(drawn, Some((expected.as_str(), Weight::Bold)));
        // Given once: the second time it is the same font, not another copy of its name.
        assert_eq!(load(&bold).font, first);
        assert_eq!(load(&file(b"not a font".to_vec())).font, None);
        Ok(())
    }
}
