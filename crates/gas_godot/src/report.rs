//! What goes wrong is said in the engine's error list, never swallowed.

use godot::prelude::*;

pub(crate) fn report(parts: &[&str]) {
    let text = parts.concat();
    godot::global::push_error(&[GString::from(&text).to_variant()]);
}
