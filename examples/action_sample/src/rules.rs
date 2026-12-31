//! What the game declares is written from its document (attributes, tags,
//! effects and abilities); here the world is made and the rules are handed to
//! the adapters.

use gas_core::library::Library;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::values::RandomStream;
use gas_core::world::{Limits, World, WorldConfig};
use gas_godot::engine_stream;
use godot::prelude::{GString, ToGodot};

pub use crate::generated::{HEALTH, MANA};
pub const EVENT: &str = "Event.Strike";
pub const IMPACT: &str = "Cue.Strike.Impact";
pub const FLASH: &str = "Cue.Strike.Flash";
/// The cooldown of Strike in the document, which the sample waits out.
pub const COOLDOWN_SECONDS: f64 = 2.0;

fn declarations(table: &TagTable) -> Option<Library> {
    let mut library = Library::default();
    crate::generated::declare(&mut library, table)?;
    crate::extra::declare(&mut library, table)?;
    Some(library)
}

fn world(random: RandomStream) -> Option<World> {
    let mut tags = TagDeclarations::default();
    crate::generated::tags(&mut tags)?;
    crate::extra::tags(&mut tags)?;
    let config = WorldConfig {
        limits: Limits::default(),
        table: TagTable::build(&tags).ok()?,
        random: Box::new(random),
    };
    World::new(config).ok()
}

/// Hand the game's rules to the adapter; a game that fails here has no world.
pub fn install() {
    let Some(world) = world(engine_stream()) else {
        return;
    };
    let Some(library) = declarations(world.table()) else {
        return;
    };
    // A game whose content fails installs neither its world nor its content.
    let Some(content) = crate::generated::content(&library, world.table()) else {
        godot::global::push_error(&[
            GString::from("The content of the sample is not whole.").to_variant()
        ]);
        return;
    };
    if rpg_godot::install_game(world, library, content).is_err() {
        godot::global::push_error(&[GString::from(
            "The sample was already installed, or its world is at work.",
        )
        .to_variant()]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The content of the sample is built from its own rules without the engine, as the library
    /// does when it loads: a content that cannot be built installs nothing.
    #[test]
    fn the_content_of_the_sample_builds_from_its_rules() {
        let built = world(RandomStream::new(0))
            .and_then(|world| {
                let library = declarations(world.table())?;
                crate::generated::content(&library, world.table())
            })
            .is_some();
        assert!(built);
    }
}
