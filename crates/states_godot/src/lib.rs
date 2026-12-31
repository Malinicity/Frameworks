//! State trees in Godot. A game links this beside `gas_godot`, installs its
//! compiled trees once and puts a [`StateTreeRunner`] in its scenes.

#![forbid(unsafe_code)]

mod announce;
mod asker;
mod casts;
mod duties;
mod halt;
mod maps;
#[doc(hidden)]
pub mod measure;
mod probe;
mod queries;
mod runner;
mod save;
mod seek;
mod show;
mod signals;
mod tasks;
mod variables;

use godot::prelude::*;
use states_core::TreeCode;
use states_core::query::QueryCode;
use std::cell::Cell;

pub use asker::QueryRunner;
pub use runner::StateTreeRunner;

thread_local! {
    static TREES: Cell<&'static [&'static dyn TreeCode]> = const { Cell::new(&[]) };
}

/// The trees of the game and the queries they run, for the runners to find by
/// name.
pub fn install(
    trees: &'static [&'static dyn TreeCode],
    queried: &'static [&'static dyn QueryCode],
) {
    TREES.set(trees);
    queries::install(queried);
}

/// Before the library that holds the trees is unloaded.
pub fn forget() {
    TREES.set(&[]);
    queries::forget();
}

fn find(name: &str) -> Option<&'static dyn TreeCode> {
    TREES.get().iter().find(|code| code.name() == name).copied()
}

fn fail(text: &str) {
    godot::global::push_error(&[GString::from(text).to_variant()]);
}
