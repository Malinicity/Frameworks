//! What reading out of a variable gives, and what a warmed tick asks the heap for.

use crate::ops::{ask, int, new_object, text};
use crate::{Done, Scenario, say};
use godot::prelude::*;

pub(super) fn lending() -> Box<dyn Scenario> {
    let Some(keeper) = new_object("Keeper") else {
        say(&[text("MISSING Keeper")]);
        return Box::new(Done);
    };
    // Only a Release library can carry the counter: a Debug one has its own.
    let known = godot::classes::ClassDb::singleton().class_exists("HandCount");
    let counter = known.then(|| new_object("HandCount")).flatten();
    let made = || {
        let held = counter.as_ref()?;
        ask(held, "made", &[]).try_to::<i64>().ok()
    };
    ask(&keeper, "fill", &[]);
    // What the first call of each sets up is not what a tick costs.
    let warmed = ask(&keeper, "tick", &[int(64)]);
    ask(&keeper, "peek", &[int(1)]);
    let spent = |turns: i64| {
        let before = made()?;
        ask(&keeper, "tick", &[int(turns)]);
        ask(&keeper, "peek", &[int(1)]);
        Some(made()? - before)
    };
    let more = spent(1).zip(spent(1000)).map(|(few, many)| many - few);
    say(&[text("TICK "), warmed]);
    say(&[
        text("PEEK "),
        ask(&keeper, "peek", &[int(0)]),
        text(" "),
        ask(&keeper, "peek", &[int(9)]),
    ]);
    say(&[
        text("MORE "),
        more.map_or_else(Variant::nil, |more| more.to_variant()),
    ]);
    say(&[text("SOUGHT "), ask(&keeper, "sought", &[])]);
    say(&[text("SWAPPED "), ask(&keeper, "swapped", &[])]);
    say(&[text("AFTER "), ask(&keeper, "peek", &[int(0)])]);
    ask(&keeper, "fill", &[]);
    say(&[text("EACH "), ask(&keeper, "each", &[])]);
    say(&[text("LEFT "), ask(&keeper, "peek", &[int(0)])]);
    Box::new(Done)
}
