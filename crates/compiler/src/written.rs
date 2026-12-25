//! Everything the compiler writes for the cores of the game, as one file.

use crate::dialogue::{WRITTEN, dialogues};
use crate::gas::gas;
use crate::host::{Parts, admit_trees, host};
use crate::items::items;
use crate::quests::quests;
use crate::states::{Mark, broken, states, tied};
use visual::graph::SymbolId;
use visual::semantic::{Held, Symbols};

/// Why a document cannot become content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Wrong {
    pub(crate) why: &'static str,
    pub(crate) at: Option<At>,
}

/// The part of a declaration at fault, counted as the declaration counts them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum At {
    /// A dialogue and one of its beats.
    Beat(SymbolId, u32),
    /// A state tree and one of its states.
    State(SymbolId, u32),
    /// A state tree, for what no one state says.
    Tree(SymbolId),
}

impl Wrong {
    /// The same, at beat `at` of the dialogue `dialogue`.
    pub(crate) fn beat(why: &'static str, dialogue: SymbolId, at: usize) -> Self {
        let at = u32::try_from(at).ok().map(|at| At::Beat(dialogue, at));
        Self { why, at }
    }

    /// The same, at state `at` of the state tree `tree`.
    pub(crate) fn state(why: &'static str, tree: SymbolId, at: usize) -> Self {
        let at = u32::try_from(at).ok().map(|at| At::State(tree, at));
        Self { why, at }
    }

    pub(crate) fn tree(why: &'static str, tree: SymbolId) -> Self {
        Self {
            why,
            at: Some(At::Tree(tree)),
        }
    }
}

impl From<&'static str> for Wrong {
    fn from(why: &'static str) -> Self {
        Self { why, at: None }
    }
}

/// What a document holds for the cores, section by section, each written once.
pub(crate) struct Sections {
    dialogues: Option<String>,
    gas: Option<String>,
    items: Option<String>,
    quests: Option<String>,
    host: Option<String>,
    states: Option<String>,
    /// The lines of the section of states where a state is entered.
    marks: Vec<Mark>,
    /// Whether the trees reach the other systems of the game.
    tied: bool,
    /// Whether there are rows only the rules take in.
    ruled: bool,
    /// Whether there are rows only the whole content of the cores takes in.
    hosted: bool,
    /// Whether there are rows of quests and no quest to take them in.
    questless: bool,
    /// Whether no table of the game has rows, so that only a build needs the content:
    /// source written for a game of its own has no use for it.
    bare: bool,
    /// What keeps a document with no table of its game from installing one.
    lacking: Option<Wrong>,
    /// The first name of an absent table that the rows use: source may, a game may not.
    undeclared: Option<&'static str>,
}

/// The tables whose rows declare something of the game, by what takes them in.
const RULED: [&str; 2] = ["Ability", "Change"];
const HOSTED: [&str; 5] = ["Bag", "Kit", "Reward", "Event", "Level"];
const QUESTED: [&str; 4] = ["Objective", "Requirement", "Failure", "Reward"];
/// The tables without which a document is source: its numbers may name rows that the
/// game brings itself.
pub(crate) const GAME: [&str; 3] = ["Item", "Bag", "Quest"];
const TABLED: [&str; 8] = [
    "Item", "Bag", "Quest", "Slot", "Kit", "Reward", "Event", "Level",
];

/// Rows that a build would leave out without a word.
const DROPPED: &str = "Incomplete game content. Ability and Change rows need the attributes, tags or effects of the rules; Bag, Kit, Reward, Event and Level rows need the table Item or Quest with rows, or a dialogue. Use Write Content for source only.";
const QUESTLESS: &str = "Incomplete game content. Objective, Requirement, Failure and Reward rows need the table Quest with rows. Use Write Content for source only.";
const NO_BAG: &str = "Incomplete game content. Item rows need the table Bag with a row. Use Write Content for source only.";

/// Whether a table of one of these kinds holds rows.
pub(crate) fn declares(symbols: &Symbols, kinds: &[&str]) -> bool {
    symbols.contents.iter().any(|held| {
        matches!(&held.what, Held::Table(table) if !table.rows.is_empty()
            && symbols.structure(table.of).is_some_and(|of| kinds.contains(&&*of.name)))
    })
}

/// What the library of a game installs when the engine loads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Install {
    /// The one world, with the rules of the game when it declares them.
    Gas { rules: bool },
    /// The content of the cores too; `gas` tells whether the document declares rules.
    Rpg { gas: bool },
}

/// The sections of `symbols`. A table that cannot be held is refused with what is wrong.
pub(crate) fn sections(symbols: &Symbols) -> Result<Sections, Wrong> {
    broken(symbols)?;
    let (dialogues, items, quests) = (dialogues(symbols)?, items(symbols)?, quests(symbols)?);
    let parts = Parts {
        items: items.as_deref(),
        quests: quests.as_deref(),
        dialogues: dialogues.as_deref(),
    };
    let tied = tied(symbols);
    let installed = host(symbols, &parts).and_then(|host| {
        if tied && host.is_some() {
            admit_trees(symbols)?;
        }
        Ok(host)
    });
    let (host, lacking) = match installed {
        Ok(host) => (host, None),
        // With no table of its game it is source: a build says what its rows lack.
        Err(wrong) if !declares(symbols, &GAME) => (None, Some(wrong)),
        Err(wrong) => return Err(wrong),
    };
    // A tree that reaches the cores without a host is told what a host lacks instead.
    if !tied {
        admit_trees(symbols)?;
    }
    let (states, marks) = match states(symbols)? {
        Some(section) => (Some(section.text), section.marks),
        None => (None, Vec::new()),
    };
    let (host, undeclared) = match host {
        Some((text, undeclared)) => (Some(text), undeclared),
        None => (None, None),
    };
    Ok(Sections {
        dialogues,
        gas: gas(symbols)?,
        states,
        marks,
        tied,
        questless: quests.is_none() && declares(symbols, &QUESTED),
        items,
        quests,
        host,
        ruled: declares(symbols, &RULED),
        hosted: declares(symbols, &HOSTED),
        bare: !declares(symbols, &TABLED),
        lacking,
        undeclared,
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
            &self.states,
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

    /// What a game built from this document installs: the cores it has content for. A
    /// document whose rows need a table it lacks is refused: it is source, not a game.
    pub(crate) fn install(&self) -> Result<Option<Install>, Wrong> {
        let gas = self.gas.is_some();
        let host = self.host.is_some();
        let content = self.dialogues.is_some() || self.items.is_some() || self.quests.is_some();
        if !host && (content || self.tied) {
            return Err(match self.lacking {
                Some(wrong) => wrong,
                None => Wrong::from(NO_BAG),
            });
        }
        if self.ruled && !gas {
            return Err(DROPPED.into());
        }
        if let Some(why) = self.undeclared {
            return Err(why.into());
        }
        if self.questless {
            return Err(QUESTLESS.into());
        }
        if self.hosted && !host {
            return Err(DROPPED.into());
        }
        Ok(match host {
            true => Some(Install::Rpg { gas }),
            false => (gas || self.trees()).then_some(Install::Gas { rules: gas }),
        })
    }

    /// Whether the game has state trees to install.
    pub(crate) fn trees(&self) -> bool {
        self.states.is_some()
    }

    /// The marks of the states, placed in the text of `rendered`: the section
    /// of states is the last of it.
    pub(crate) fn marks(&self, rendered: &str) -> impl Iterator<Item = Mark> {
        let states = self.states.as_deref().map_or(0, str::len);
        let start = rendered.len().saturating_sub(states);
        self.marks.iter().map(move |mark| {
            let mut mark = mark.clone();
            mark.at = mark.at.start + start..mark.at.end + start;
            mark
        })
    }
}

/// The dialogues and the items of the symbols as the Rust that the game's own
/// library includes, or `None` when there is nothing to write. A table of items
/// that cannot be held is refused with what is wrong.
pub fn content(symbols: &Symbols) -> Result<Option<String>, &'static str> {
    let mut held = sections(symbols).map_err(|wrong| wrong.why)?;
    if held.bare {
        held.host = None;
    }
    Ok(held.render())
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
    fn a_whole_document_installs_the_cores_and_items_with_no_bag_are_refused() {
        let Some(mut symbols) = sample() else {
            assert!(sample().is_some(), "the sample decodes");
            return;
        };
        let whole = sections(&symbols).map(|held| held.install());
        assert_eq!(whole, Ok(Ok(Some(Install::Rpg { gas: true }))));
        // The bag is what holds the items: without it the rest is only source.
        symbols
            .contents
            .retain(|held| !held.name.eq_ignore_ascii_case("bag"));
        symbols.structures.retain(|held| &*held.name != "Bag");
        let partial = sections(&symbols).map(|held| held.install());
        assert!(matches!(partial, Ok(Err(wrong)) if wrong.why.contains("table Bag")));
        assert!(
            sections(&symbols).is_ok_and(|held| held.render().is_some()),
            "the source can still be written"
        );
    }
}
