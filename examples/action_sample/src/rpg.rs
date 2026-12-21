//! What the sample adds to the content its document writes: the ability a
//! dialogue may ask for and the tags its checks use.

use crate::rules::{BLESSED, WOLF};
use dialogue_core::bridge::Keys;
use gas_core::library::Library;
use gas_core::tags::TagTable;
use rpg_godot::Content;

/// Everything the three nodes need, or nothing if a declaration is wrong.
pub fn content(library: &Library, table: &TagTable) -> Option<Content> {
    let mut content = crate::generated::content(library, table)?;
    content.abilities = vec!["Mend"];
    content.keys = Keys {
        tags: vec![table.find(WOLF)?, table.find(BLESSED)?],
        abilities: Vec::new(),
    };
    Some(content)
}
