//! The room of the world of a linked game is stated by one source of its own,
//! written from typed capacities.

use super::{Outcome, plain, sample};
use compiler::{Generated, Input, WorldLimit, WorldLimits, compile};

fn game() -> Result<Generated, Box<dyn std::error::Error>> {
    let authoring = sample()?;
    Ok(compile(&Input::capture(&authoring, |_| None)?)?)
}

fn text<'a>(generated: &'a Generated, path: &str) -> Option<&'a str> {
    let mut files = generated.files.iter().chain(&generated.cores);
    let found = files.find(|file| file.path == path);
    found.map(|file| file.text.as_str())
}

#[test]
fn a_game_takes_the_room_the_core_takes_until_one_is_chosen() -> Outcome {
    let generated = game()?;
    assert!(generated.has_world());
    let content = text(&generated, "src/content.rs").ok_or("no content")?;
    assert!(content.contains("#[path = \"limits.rs\"]\nmod limits;"));
    assert!(content.contains("limits: limits::world(),"));
    let room = text(&generated, "src/limits.rs").ok_or("no room")?;
    assert!(room.contains("{\n    gas_core::world::Limits::default()\n}"));
    Ok(())
}

#[test]
fn only_the_chosen_capacities_are_named_and_the_identity_follows() -> Outcome {
    let plain = game()?;
    let mut limits = WorldLimits::default();
    assert!(limits.set(WorldLimit::Entities, 512));
    assert!(limits.set(WorldLimit::Receipts, 8));
    let mut made = plain.clone();
    made.limit_world(&limits);
    let room = text(&made, "src/limits.rs").ok_or("no room")?;
    assert!(room.contains(
        "gas_core::world::Limits {\n        entities: 512,\n        receipts: 8,\n        ..gas_core::world::Limits::default()\n    }"
    ));
    assert_eq!(
        text(&made, "src/content.rs"),
        text(&plain, "src/content.rs")
    );
    assert_ne!(made.identity(), plain.identity());
    made.limit_world(&WorldLimits::default());
    assert_eq!(made, plain);

    for limit in WorldLimit::ALL {
        assert!(limits.set(limit, limit.ceiling()));
    }
    let mut full = plain.clone();
    full.limit_world(&limits);
    let room = text(&full, "src/limits.rs").ok_or("no room")?;
    assert!(!room.contains("default()"));
    for limit in WorldLimit::ALL {
        let line = [limit.name(), ": ", &limit.ceiling().to_string(), ","].concat();
        assert!(room.contains(&line), "{line}");
    }
    Ok(())
}

#[test]
fn a_capacity_outside_its_range_is_refused_and_keeps_the_one_before() {
    let mut limits = WorldLimits::default();
    for limit in WorldLimit::ALL {
        assert_eq!(WorldLimit::named(limit.name()), Some(limit));
        assert!(!limits.set(limit, 0));
        assert!(!limits.set(limit, limit.ceiling() + 1));
        assert_eq!(limits.chosen(limit), None);
        assert_eq!(limits.of(limit), limit.standard());
    }
    assert!(limits.set(WorldLimit::Tags, 9));
    assert!(!limits.set(WorldLimit::Tags, 0));
    assert_eq!(limits.of(WorldLimit::Tags), 9);
}

/// The defaults shown to an author are those the core takes, and a capacity
/// added to the core is one that can be chosen.
#[test]
fn the_standard_capacities_are_those_of_the_core() -> Outcome {
    let generated = game()?;
    let core = text(&generated, "cores/gas_core/src/world/entity.rs").ok_or("no core")?;
    let (_, defaults) = core
        .split_once("impl Default for Limits {")
        .ok_or("no default")?;
    let (_, body) = defaults
        .split_once(" Self {\n        Self {\n")
        .ok_or("no fields")?;
    let (body, _) = body.split_once('}').ok_or("no end")?;
    let held: Vec<&str> = body.lines().map(str::trim).collect();
    let held: Vec<&str> = held.into_iter().filter(|line| !line.is_empty()).collect();
    // Both read the figures of `world::standard`: each field takes the one of its own name.
    let said = WorldLimit::ALL.map(|limit| {
        [
            limit.name(),
            ": standard::",
            &limit.name().to_uppercase(),
            ",",
        ]
        .concat()
    });
    assert_eq!(held, said);
    Ok(())
}

#[test]
fn a_library_without_a_world_has_no_room_to_choose() -> Outcome {
    let authoring = plain(7)?;
    let mut generated = compile(&Input::capture(&authoring, |_| None)?)?;
    let before = generated.clone();
    let mut limits = WorldLimits::default();
    assert!(limits.set(WorldLimit::Entities, 2));
    generated.limit_world(&limits);
    assert!(!generated.has_world());
    assert_eq!(generated, before);
    Ok(())
}
