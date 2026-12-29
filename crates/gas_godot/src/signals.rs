//! How a node of an adapter emits: only when somebody is connected, so that with nobody an
//! emission builds nothing. The name is made once, with the node, and the arguments only
//! after the question.

use crate::report::report;
use godot::classes::Object;
use godot::obj::{Inherits, WithBaseField};
use godot::prelude::*;

/// The names of signals a node emits, made once with it. Each field is called as its signal.
#[macro_export]
macro_rules! signal_names {
    ($(#[$held:meta])* $seen:vis struct $name:ident { $($signal:ident),+ $(,)? }) => {
        $(#[$held])*
        $seen struct $name {
            $($seen $signal: godot::builtin::StringName,)+
        }

        impl Default for $name {
            fn default() -> Self {
                Self {
                    $($signal: godot::builtin::StringName::from(stringify!($signal)),)+
                }
            }
        }
    };
}

pub trait Tell: WithBaseField {
    /// Emits `name` when it has a receiver, with what `said` makes then. The node is free for
    /// its receivers meanwhile, as under the typed signals of the engine binding.
    fn tell<const N: usize>(
        &mut self,
        name: StringName,
        said: impl FnOnce(&mut Self) -> [Variant; N],
    );
}

impl<T> Tell for T
where
    T: WithBaseField,
    T::Base: Inherits<Object>,
{
    fn tell<const N: usize>(
        &mut self,
        name: StringName,
        said: impl FnOnce(&mut Self) -> [Variant; N],
    ) {
        if !self.base().upcast_ref::<Object>().has_connections(&name) {
            return;
        }
        let said = said(self);
        let sent = self
            .base_mut()
            .upcast_mut::<Object>()
            .try_emit_signal(&name, &said);
        if sent.is_err() {
            report(&["A signal could not be emitted: ", &name.to_string()]);
        }
    }
}
