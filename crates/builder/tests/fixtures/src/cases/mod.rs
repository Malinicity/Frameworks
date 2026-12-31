//! The cases of the tests, by name. A name is chosen in the test and in the scene it writes; a
//! name that is not here is said and the engine quits.

mod basic;
mod classes;
mod costs;
mod debugging;
mod engine;
mod flow;
mod lasting;
mod lending;
mod listeners;
mod moving;
mod network;
mod pictures;
mod resources;
mod saving;
mod second;
mod services;
mod steps;
mod third;
mod words;

use super::{Done, Scenario};
use godot::prelude::*;

/// Begin the case `name` in `host`, or say nothing when there is no such case.
pub(crate) fn begin(name: &str, argument: &str, host: &mut Gd<Node>) -> Option<Box<dyn Scenario>> {
    Some(match name {
        "basic" => basic::basic(host),
        "waits" => basic::waits(host),
        "paused" => basic::paused(host),
        "stack" => basic::stack(),
        "frames" => basic::frames(host),
        "captures" => basic::captures(host),
        "owners" => basic::owners(host),
        "reports" => second::reports(host),
        "order" => second::order(host),
        "below" => second::below(),
        "boundary" => second::boundary(),
        "stages" => second::stages(host),
        "reentry" => second::reentry(host),
        "terms" => second::terms(argument.parse().ok()?),
        "lasting" => lasting::lasting(host),
        "lending" => lending::lending(),
        "heirs" => classes::heirs(host),
        "members" => classes::members(host),
        "save" => classes::save(),
        "load" => classes::load(),
        "travel" => classes::travel(host),
        "quiet" => classes::quiet(host),
        "moving" => moving::moving(host),
        "held" => moving::held(host),
        "keyed" => moving::keyed(host),
        "listeners" => listeners::listeners(host),
        "interfaces" => listeners::interfaces(host),
        "flow" => flow::flow(host),
        "interface" => flow::interface(host),
        "spoken" => flow::spoken(host),
        "construct" => engine::construct(host),
        "player" => engine::player(host),
        "properties" => resources::properties(host),
        "projectile" => resources::projectile(host),
        "services" => services::services(host),
        "steps" => steps::steps(host),
        "pixels" => pictures::pixels(argument),
        "project" => words::project(),
        "total" => words::total(),
        "words" => words::words_case(),
        "labels" => words::labels(),
        "saves_first" => saving::first(),
        "saves_next" => saving::next(),
        "saves_back" => saving::back(),
        "costs" => costs::costs(host),
        "say" => debugging::speak(),
        "strike" => debugging::strike(1),
        "strike_twice" => debugging::strike(2),
        "twice" => debugging::twice(),
        "slow" => debugging::slow(),
        "repeating" => debugging::repeating(),
        "add" => debugging::add(),
        "identity" => debugging::actors(host, false),
        "twins" => debugging::actors(host, true),
        "numbers" => third::numbers(),
        "gate" => third::gate(host),
        "refused" => third::refused(),
        "shared" => third::shared(),
        _ => return None,
    })
}

/// A case that has said everything at its beginning.
pub(super) fn finished() -> Box<dyn Scenario> {
    Box::new(Done)
}
