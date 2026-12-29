//! The animation libraries of a mixer: a property it lists only for the ones it
//! holds, and that it cannot be given none of.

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
