//! The cores a game can link, as the files of its crate: they are laid out
//! beside its sources, so the one library of a game holds the one world.

use crate::emit::SourceFile;

include!(concat!(env!("OUT_DIR"), "/cores.rs"));

/// What the manifest of a game that links the cores adds to its dependencies.
pub(crate) const DEPENDENCIES: &str = "gas_core = { path = \"cores/gas_core\" }
gas_godot = { path = \"cores/gas_godot\" }
rpg_godot = { path = \"cores/rpg_godot\" }
dialogue_core = { path = \"cores/dialogue_core\", features = [\"quest\"] }
inventory_core = { path = \"cores/inventory_core\", features = [\"gas\"] }
quest_core = { path = \"cores/quest_core\", features = [\"inventory\"] }
states_core = { path = \"cores/states_core\", features = [\"gas\"] }
states_godot = { path = \"cores/states_godot\" }
";

pub(crate) fn files() -> Vec<SourceFile> {
    CORES
        .iter()
        .map(|(path, text)| SourceFile {
            path: String::from(*path),
            text: String::from(*text),
        })
        .collect()
}
