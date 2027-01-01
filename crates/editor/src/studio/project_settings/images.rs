//! The icon and the boot image of Project Settings: the `res://` path typed for
//! each, empty for the engine's own.

use builder::{APPLICATION_IMAGES, BOOT_IMAGE, ICON_IMAGE, Json};
use std::collections::BTreeMap;

/// Each image by the engine's key, with what the dialog calls it.
pub(in crate::studio) const SHOWN: [(&str, &str); 2] =
    [(ICON_IMAGE, "Icon"), (BOOT_IMAGE, "Boot splash")];

/// The path written for each image, as read or as typed.
pub type Texts = BTreeMap<&'static str, String>;

pub(super) fn texts(settings: &str) -> Texts {
    let named = builder::application_images(settings);
    let held = APPLICATION_IMAGES.iter().filter_map(|(key, _)| {
        let (_, value) = named.iter().find(|(name, _)| name == key)?;
        Some((*key, value.text()?.to_owned()))
    });
    held.collect()
}

pub(super) fn typed<'a>(texts: &'a Texts, key: &str) -> &'a str {
    texts.get(key).map_or("", String::as_str)
}

/// The images `now` changes from `held`, as the writer of the file takes them.
pub(super) fn changes(held: &Texts, now: &Texts) -> Vec<(String, Json)> {
    let touched = APPLICATION_IMAGES.iter().filter_map(|(key, _)| {
        let path = typed(now, key).trim();
        (path != typed(held, key)).then(|| {
            let value = if path.is_empty() {
                Json::Null
            } else {
                Json::Text(path.to_owned())
            };
            ((*key).to_owned(), value)
        })
    });
    touched.collect()
}
