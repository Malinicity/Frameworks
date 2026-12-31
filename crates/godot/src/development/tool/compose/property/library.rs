//! What a holder lists only once it holds it: the animation libraries of a mixer, which
//! it cannot be given none of, and the items of a theme.

use super::super::super::sets::takes_library;
use super::empty;
use godot::classes::theme::DataType;
use godot::classes::{AnimationMixer, ClassDb, Node, Object, Theme};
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
    let (kind, data) = (parts.next()?, parts.next()?);
    // The names a theme takes; the engine reports any other as an error.
    let named = |held: &str| {
        let allowed = |held: char| held.is_ascii_alphanumeric() || held == '_';
        !held.is_empty() && held.chars().all(allowed)
    };
    // `Type/base_type` declares a variation, which the engine refuses of a class it has.
    if data == "base_type" {
        let free = named(kind) && !ClassDb::singleton().class_exists(kind);
        let whole = parts.next().is_none();
        return (free && whole).then(|| declaration(VariantType::STRING_NAME, ""));
    }
    let item = parts.next()?;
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
    Some(declaration(ty, class))
}

/// Take an item, or a variation, out of a theme. A theme starts with none, and an item given
/// no value would stay listed and be saved. False when the property is not one of a theme.
pub(super) fn drop_theme_item(holder: &Gd<Object>, name: &str) -> bool {
    let Ok(mut theme) = holder.clone().try_cast::<Theme>() else {
        return false;
    };
    let mut parts = name.split('/');
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(kind), Some("base_type"), None, _) => {
            if !theme.get_type_variation_base(kind).is_empty() {
                theme.clear_type_variation(kind);
            }
        }
        (Some(kind), Some(data), Some(item), None) => {
            let data = match data {
                "colors" => DataType::COLOR,
                "constants" => DataType::CONSTANT,
                "fonts" => DataType::FONT,
                "font_sizes" => DataType::FONT_SIZE,
                "icons" => DataType::ICON,
                "styles" => DataType::STYLEBOX,
                _ => return false,
            };
            // The engine reports clearing an item the theme does not list as an error.
            let held = theme.get_theme_item_list(data, kind);
            if held.as_slice().iter().any(|held| *held == item) {
                theme.clear_theme_item(data, item, kind);
            }
        }
        _ => return false,
    }
    true
}

/// A property as the engine lists one, of the fields that are read here.
fn declaration(ty: VariantType, class: &str) -> VarDictionary {
    let mut held = VarDictionary::new();
    held.set("type", &i64::from(ty.ord()).to_variant());
    held.set("hint_string", &class.to_variant());
    held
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
