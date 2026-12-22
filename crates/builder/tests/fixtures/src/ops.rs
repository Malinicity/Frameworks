//! Small helpers for what the cases do with objects of the engine and of the generated games.

use godot::classes::{ClassDb, Node};
use godot::prelude::*;

pub(crate) fn int(value: i64) -> Variant {
    value.to_variant()
}

pub(crate) fn real(value: f64) -> Variant {
    value.to_variant()
}

pub(crate) fn text(value: &str) -> Variant {
    value.to_variant()
}

/// Call a method of `object`; a call the engine refuses gives nothing, as it does in a script.
pub(crate) fn ask<T: Inherits<Object>>(
    object: &Gd<T>,
    method: &str,
    arguments: &[Variant],
) -> Variant {
    let mut object = object.clone().upcast::<Object>();
    object
        .try_call(method, arguments)
        .map_or_else(|_| Variant::nil(), |given| given)
}

/// The value of a property of `object`.
pub(crate) fn get<T: Inherits<Object>>(object: &Gd<T>, property: &str) -> Variant {
    object.clone().upcast::<Object>().get(property)
}

/// Set a property of `object`.
pub(crate) fn put<T: Inherits<Object>>(object: &Gd<T>, property: &str, value: Variant) {
    object.clone().upcast::<Object>().set(property, &value);
}

/// Emit a signal of `object` with `arguments`.
pub(crate) fn emit<T: Inherits<Object>>(object: &Gd<T>, signal: &str, arguments: &[Variant]) {
    let mut parts = vec![signal.to_variant()];
    parts.extend_from_slice(arguments);
    object
        .clone()
        .upcast::<Object>()
        .emit_signal(signal, arguments);
}

/// A new object of the class `name`, of the engine or of a generated game.
pub(crate) fn new_object(name: &str) -> Option<Gd<Object>> {
    ClassDb::singleton()
        .instantiate(name)
        .try_to::<Gd<Object>>()
        .ok()
}

/// A new node of the class `name`.
pub(crate) fn new_node(name: &str) -> Option<Gd<Node>> {
    new_object(name).and_then(|object| object.try_cast::<Node>().ok())
}

/// Connect `signal` of `object` to `handler`.
pub(crate) fn listen<T: Inherits<Object>>(object: &Gd<T>, signal: &str, handler: &Callable) {
    object.clone().upcast::<Object>().connect(signal, handler);
}

/// A callable that is given what a signal carries.
pub(crate) fn hear(name: &'static str, mut run: impl FnMut(&[&Variant]) + 'static) -> Callable {
    Callable::from_fn(name, move |arguments| -> Variant {
        run(arguments);
        Variant::nil()
    })
}

/// Say a line made of the parts, each as text, with nothing between them.
pub(crate) fn line(parts: &[Variant]) {
    crate::say(parts);
}

/// A `Vector2`.
pub(crate) fn v2(x: f64, y: f64) -> Vector2 {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the engine's vectors are single precision"
    )]
    Vector2::new(x as f32, y as f32)
}

/// The tree of the case; it is the main loop, so it is there before its root is in it.
pub(crate) fn tree() -> Option<Gd<godot::classes::SceneTree>> {
    godot::classes::Engine::singleton()
        .get_main_loop()?
        .try_cast::<godot::classes::SceneTree>()
        .ok()
}

/// What `left == right` is in a script.
pub(crate) fn equals(left: &Variant, right: &Variant) -> Variant {
    left.evaluate(right, godot::builtin::VariantOperator::EQUAL)
        .map_or_else(Variant::nil, |held| held)
}

/// What `left != right` is in a script.
pub(crate) fn differs(left: &Variant, right: &Variant) -> Variant {
    left.evaluate(right, godot::builtin::VariantOperator::NOT_EQUAL)
        .map_or_else(Variant::nil, |held| held)
}

/// An `Array[int]`.
pub(crate) fn ints(items: &[i64]) -> Variant {
    items.iter().copied().collect::<Array<i64>>().to_variant()
}

/// An `Array[String]`.
pub(crate) fn words(items: &[&str]) -> Variant {
    items
        .iter()
        .map(|held| GString::from(*held))
        .collect::<Array<GString>>()
        .to_variant()
}
