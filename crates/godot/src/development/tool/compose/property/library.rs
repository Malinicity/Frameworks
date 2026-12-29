//! What a holder lists only once it holds it: the animation libraries of a mixer, which
//! it cannot be given none of, and the items of a theme.

use super::super::super::sets::takes_library;
use super::empty;
use godot::classes::{AnimationMixer, Node, Object};
use godot::prelude::*;

/// What the property of a library the mixer does not hold yet would say.
pub(super) fn new_library(node: &Gd<Node>, name: &str) -> Option<VarDictionary> {
    takes_library(&node.clone().upcast::<Object>(), name).then(|| {
        let mut item = VarDictionary::new();
        item.set("type", &i64::from(VariantType::OBJECT.ord()).to_variant());
        item.set("hint_string", &"AnimationLibrary".to_variant());
        item
    })
}

/// What an item of a theme that does not hold it yet would say: `Button/colors/font_color`.
pub(super) fn new_theme_item(holder: &Gd<Object>, name: &str) -> Option<VarDictionary> {
    if !holder.is_class("Theme") {
        return None;
    }
    let mut parts = name.split('/');
    let (kind, data, item) = (parts.next()?, parts.next()?, parts.next()?);
    // The names a theme takes; the engine reports any other as an error.
    let named = |held: &str| {
        let allowed = |held: char| held.is_ascii_alphanumeric() || held == '_';
        !held.is_empty() && held.chars().all(allowed)
    };
    if parts.next().is_some() || !named(kind) || !named(item) {
        return None;
    }
    let (ty, class) = match data {
        "colors" => (VariantType::COLOR, ""),
        "constants" | "font_sizes" => (VariantType::INT, ""),
        "fonts" => (VariantType::OBJECT, "Font"),
        "icons" => (VariantType::OBJECT, "Texture2D"),
        "styles" => (VariantType::OBJECT, "StyleBox"),
        _ => return None,
    };
    let mut held = VarDictionary::new();
    held.set("type", &i64::from(ty.ord()).to_variant());
    held.set("hint_string", &class.to_variant());
    Some(held)
}

/// Set the property as the node takes it. A mixer asked to hold no library
/// removes the one it holds and then complains of being given none, so it is
/// only told to remove it.
pub(super) fn write(node: &mut Gd<Node>, name: &str, value: &Variant) {
    let library = name.strip_prefix("libraries/");
    let mixer = node.clone().try_cast::<AnimationMixer>().ok();
    match library.zip(mixer).filter(|_| empty(value)) {
        Some((library, mut mixer)) => {
            if mixer.has_animation_library(library) {
                mixer.remove_animation_library(library);
            }
        }
        None => node.set(name, value),
    }
}
