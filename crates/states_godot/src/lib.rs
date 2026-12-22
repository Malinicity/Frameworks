//! State trees in Godot. A game links this beside `gas_godot`, installs its
//! compiled trees once and puts a [`StateTreeRunner`] in its scenes.

#![forbid(unsafe_code)]

mod duties;
mod runner;

use godot::prelude::*;
use states_core::TreeCode;
use std::cell::Cell;

pub use runner::StateTreeRunner;

thread_local! {
    static TREES: Cell<&'static [&'static dyn TreeCode]> = const { Cell::new(&[]) };
}

/// The trees of the game, for the runners to bind by name.
pub fn install(trees: &'static [&'static dyn TreeCode]) {
    TREES.set(trees);
}

/// Before the library that holds the trees is unloaded.
pub fn forget() {
    TREES.set(&[]);
}

fn find(name: &str) -> Option<&'static dyn TreeCode> {
    TREES.get().iter().find(|code| code.name() == name).copied()
}

fn fail(text: &str) {
    godot::global::push_error(&[GString::from(text).to_variant()]);
}
