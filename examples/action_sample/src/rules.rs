//! What the game declares is written from its document (attributes, tags,
//! effects and abilities); here the world is made and the rules are handed to
//! the adapters.

use gas_core::library::Library;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::world::{Limits, World, WorldConfig};
use gas_godot::GodotRandom;

pub use crate::generated::{HEALTH, MANA};
pub const EVENT: &str = "Event.Strike";
pub const IMPACT: &str = "Cue.Strike.Impact";
pub const BLESSED: &str = "State.Blessed";
pub const WOLF: &str = "Event.Kill.Wolf";
pub const FLASH: &str = "Cue.Strike.Flash";
/// The cooldown of Strike in the document, which the sample waits out.
pub const COOLDOWN_SECONDS: f64 = 2.0;

fn declarations(table: &TagTable) -> Option<Library> {
    let mut library = Library::default();
    crate::generated::declare(&mut library, table)?;
    crate::extra::declare(&mut library, table)?;
    Some(library)
}

fn world() -> Option<(World, TagTable)> {
    let mut tags = TagDeclarations::default();
    crate::generated::tags(&mut tags)?;
    crate::extra::tags(&mut tags)?;
    let table = TagTable::build(&tags).ok()?;
    let config = WorldConfig {
        limits: Limits::default(),
        table: TagTable::build(&tags).ok()?,
        random: Box::new(GodotRandom),
    };
    Some((World::new(config).ok()?, table))
}

/// Hand the game's rules to the adapter; a game that fails here has no world.
pub fn install() {
    let Some((world, table)) = world() else {
        return;
    };
    if let Some(library) = declarations(&table) {
        if let Some(content) = crate::rpg::content(&library, &table) {
            rpg_godot::install(content);
        }
        gas_godot::install(world, library);
    }
}
