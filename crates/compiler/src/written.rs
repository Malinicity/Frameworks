//! Everything the compiler writes for the cores of the game, as one file.

use crate::dialogue::{WRITTEN, dialogues};
use crate::gas::gas;
use crate::host::{Parts, host};
use crate::items::items;
use crate::quests::quests;
use visual::semantic::Symbols;

/// What a document holds for the cores, section by section, each written once.
pub(crate) struct Sections {
    dialogues: Option<String>,
    gas: Option<String>,
    items: Option<String>,
    quests: Option<String>,
    host: Option<String>,
}

/// What the library of a game installs when the engine loads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Install {
    /// The rules of the game and their one world.
    Gas,
    /// The content of the cores too; `gas` tells whether the document declares rules.
    Rpg { gas: bool },
}

/// The sections of `symbols`. A table that cannot be held is refused with what is wrong.
pub(crate) fn sections(symbols: &Symbols) -> Result<Sections, &'static str> {
    let (dialogues, items, quests) = (dialogues(symbols)?, items(symbols)?, quests(symbols)?);
    let parts = Parts {
        items: items.as_deref(),
        quests: quests.as_deref(),
        dialogues: dialogues.as_deref(),
    };
    let host = host(symbols, &parts)?;
    Ok(Sections {
        dialogues,
        gas: gas(symbols)?,
        items,
        quests,
        host,
    })
}

impl Sections {
    /// The source of the sections, or `None` when there is nothing to write.
    pub(crate) fn render(&self) -> Option<String> {
        let sections: Vec<&str> = [
            &self.dialogues,
            &self.gas,
            &self.items,
            &self.quests,
            &self.host,
        ]
        .into_iter()
        .flatten()
        .map(String::as_str)
        .collect();
        if sections.is_empty() {
            return None;
        }
        Some([WRITTEN, "\n\n", &sections.join("\n")].concat())
    }

    /// What a game built from this document installs. A document with the content of the
    /// cores but not the tables that install it is refused: it is source, not a game.
    pub(crate) fn install(&self) -> Result<Option<Install>, &'static str> {
        let gas = self.gas.is_some();
        if self.host.is_some() {
            return Ok(Some(Install::Rpg { gas }));
        }
        if self.dialogues.is_some() || self.items.is_some() || self.quests.is_some() {
            return Err(
                "Incomplete game content. This host requires Item, Bag and Quest. Use Write Content for source only.",
            );
        }
        Ok(gas.then_some(Install::Gas))
    }
}

/// The dialogues and the items of the symbols as the Rust that the game's own
/// library includes, or `None` when there is nothing to write. A table of items
/// that cannot be held is refused with what is wrong.
pub fn content(symbols: &Symbols) -> Result<Option<String>, &'static str> {
    Ok(sections(symbols)?.render())
}

#[cfg(test)]
mod tests {
    use super::{Install, sections};
    use visual::semantic::Symbols;

    fn sample() -> Option<Symbols> {
        let text = include_str!("../../../examples/action_sample/smith.fwdoc");
        Some(visual::document::decode(text).ok()?.symbols)
    }

    /// What a game installs follows from the tables it holds, not from the text written.
    #[test]
    fn a_whole_document_installs_the_cores_and_a_partial_one_is_refused() {
        let Some(mut symbols) = sample() else {
            assert!(sample().is_some(), "the sample decodes");
            return;
        };
        let whole = sections(&symbols).and_then(|held| held.install());
        assert_eq!(whole, Ok(Some(Install::Rpg { gas: true })));
        // The bag is what lets the game install: without it the rest is only source.
        symbols
            .contents
            .retain(|held| !held.name.eq_ignore_ascii_case("bag"));
        symbols.structures.retain(|held| &*held.name != "Bag");
        let partial = sections(&symbols).and_then(|held| held.install());
        assert!(matches!(partial, Err(why) if why.contains("Incomplete")));
        assert!(
            sections(&symbols).is_ok_and(|held| held.render().is_some()),
            "the source can still be written"
        );
    }
}
