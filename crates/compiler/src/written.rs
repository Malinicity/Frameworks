//! Everything the compiler writes for the cores of the game, as one file.

use crate::dialogue::{WRITTEN, dialogues};
use crate::gas::gas;
use crate::host::host;
use crate::items::items;
use crate::quests::quests;
use visual::semantic::Symbols;

/// The dialogues and the items of the symbols as the Rust that the game's own
/// library includes, or `None` when there is nothing to write. A table of items
/// that cannot be held is refused with what is wrong.
pub fn content(symbols: &Symbols) -> Result<Option<String>, &'static str> {
    let sections: Vec<String> = [
        dialogues(symbols)?,
        gas(symbols)?,
        items(symbols)?,
        quests(symbols)?,
        host(symbols)?,
    ]
    .into_iter()
    .flatten()
    .collect();
    if sections.is_empty() {
        return Ok(None);
    }
    Ok(Some([WRITTEN, "\n\n", &sections.join("\n")].concat()))
}
