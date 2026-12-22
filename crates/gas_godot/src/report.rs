//! What goes wrong is said in the engine's error list, never swallowed.

use godot::prelude::*;

pub(crate) fn report(parts: &[&str]) {
    let text = parts.concat();
    godot::global::push_error(&[GString::from(&text).to_variant()]);
}

/// A request that the component refuses and answers with false: told to the author as a warning,
/// since nothing of the engine failed.
pub(crate) fn refused(parts: &[&str]) {
    let text = parts.concat();
    godot::global::push_warning(&[GString::from(&text).to_variant()]);
}
