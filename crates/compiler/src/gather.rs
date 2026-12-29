//! One game from the content of every document: each table of the game is declared by one
//! of them, dialogues, state trees and queries by any. A row they name gets its number here,
//! from the tables of the whole game.

use crate::dialogue::words::upper;
use crate::origin::Origin;
use crate::refusal::{Reason, Refusal};
use crate::written::Wrong;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use visual::document::DocumentId;
use visual::graph::SymbolId;
use visual::semantic::{Content, Held, RowIndex, RowKind, RowPlace, RowWrong, Symbols};

/// What takes in the rows of a table of the game.
pub(crate) type Takes = u8;
/// Only the rules.
pub(crate) const RULED: Takes = 1;
/// Only the whole content of the cores.
pub(crate) const HOSTED: Takes = 2;
/// The quests.
pub(crate) const QUESTED: Takes = 4;
/// Without any of these a document is source: its numbers may name rows that the game
/// brings itself.
pub(crate) const GAME: Takes = 8;
/// The content of the cores, which source written for a game of its own has no use for.
pub(crate) const TABLED: Takes = 16;

macro_rules! tables {
    ($($name:literal $($takes:ident)*;)*) => {
        /// The tables the game is made of, each with what is said when two documents
        /// declare it and what takes in its rows.
        const TABLES: &[(&str, &str, Takes)] = &[$((
            $name,
            concat!(
                "The table ", $name,
                " is declared in two documents; a table of the game is declared in one."
            ),
            0 $(| $takes)*,
        )),*];
    };
}

tables! {
    "Item" GAME TABLED;
    "Bag" HOSTED GAME TABLED;
    "Quest" GAME TABLED;
    "Objective" QUESTED;
    "Requirement" QUESTED;
    "Failure" QUESTED;
    "Slot" TABLED;
    "Kit" HOSTED TABLED;
    "Reward" HOSTED QUESTED TABLED;
    "RewardItem" HOSTED QUESTED TABLED;
    "Event" HOSTED TABLED;
    "Level" HOSTED TABLED;
    "Moved" HOSTED TABLED;
    "Tag";
    "Effect";
    "Ability" RULED;
    "Change" RULED;
    "Attribute";
    "Cue";
    "EffectTag";
    "EffectGrant";
    "EffectCue";
    "Translation";
}

/// Whether the rows of the table `name` are taken in by what `takes` says.
pub(crate) fn taken_in(name: &str, takes: Takes) -> bool {
    TABLES
        .iter()
        .any(|(table, _, held)| *table == name && held & takes != 0)
}

const DIALOGUES: &str = "Two documents hold a dialogue of the same name.";
const TREES: &str = "Two documents hold a state tree of the same name.";
const QUERIES: &str = "Two documents hold a query of the same name.";

macro_rules! row_messages {
    ($what:literal, $rows:literal) => {
        [
            concat!(
                "A dialogue or a state tree names ",
                $what,
                " that no table of ",
                $rows,
                " of the project has."
            ),
            concat!(
                "A dialogue or a state tree names ",
                $what,
                " that no row of the table of ",
                $rows,
                " has."
            ),
            concat!(
                "A dialogue or a state tree names ",
                $what,
                " by number, where the table of ",
                $rows,
                " has the row: choose it by name."
            ),
        ]
    };
}

const fn row_refused(kind: RowKind, wrong: RowWrong) -> &'static str {
    let [table, row, number] = match kind {
        RowKind::Tag => row_messages!("a tag", "tags"),
        RowKind::Ability => row_messages!("an ability", "abilities"),
        RowKind::Item => row_messages!("an item", "items"),
        RowKind::Quest => row_messages!("a quest", "quests"),
        RowKind::Attribute => row_messages!("an attribute", "attributes"),
        RowKind::Event => row_messages!("an event", "events"),
        RowKind::Effect => row_messages!("an effect", "effects"),
    };
    match wrong {
        RowWrong::NoTable => table,
        RowWrong::NoRow => row,
        RowWrong::ByNumber => number,
    }
}

/// `symbols` with every row a dialogue or a state tree names put on the number `rows`
/// gives it, which is what the compiler writes.
pub(crate) fn numbered<'a>(
    symbols: &'a Symbols,
    rows: &RowIndex,
) -> Result<Cow<'a, Symbols>, Wrong> {
    let names = |held: &Content| !held.what.rows_named().is_empty();
    if !symbols.contents.iter().any(names) {
        return Ok(Cow::Borrowed(symbols));
    }
    let mut numbered = symbols.clone();
    for content in &mut numbered.contents {
        let id = content.id;
        content.what.number_rows(rows).map_err(|fault| {
            let why = row_refused(fault.kind, fault.wrong);
            match fault.place {
                RowPlace::Beat(at) => Wrong::beat(why, id, at),
                RowPlace::State(at) => Wrong::state(why, id, at),
                RowPlace::Variable => Wrong::tree(why, id),
            }
        })?;
    }
    Ok(Cow::Owned(numbered))
}

/// The content of the game as one set of declarations.
pub(crate) struct Gathered<'a> {
    pub(crate) symbols: Cow<'a, Symbols>,
    /// The first document that holds content.
    pub(crate) first: DocumentId,
    /// Where each content of `symbols` was declared.
    places: BTreeMap<SymbolId, (DocumentId, SymbolId)>,
    /// The identity in its own document of each content that has another one here.
    pub(crate) authored: BTreeMap<SymbolId, SymbolId>,
}

impl Gathered<'_> {
    /// The document and the identity there of a content of `symbols`.
    pub(crate) fn place(&self, id: SymbolId) -> (DocumentId, SymbolId) {
        self.places.get(&id).map_or((self.first, id), |held| *held)
    }
}

/// The name of the game table a content declares.
fn table_of<'a>(symbols: &'a Symbols, content: &Content) -> Option<&'a str> {
    let table = content.table().filter(|table| table.source.is_here())?;
    let structure = symbols.structure(table.of)?;
    TABLES
        .iter()
        .any(|(name, ..)| *name == &*structure.name)
        .then_some(&*structure.name)
}

/// Whether the game takes anything of the content.
fn taken(symbols: &Symbols, content: &Content) -> bool {
    match content.what {
        Held::Table(_) => table_of(symbols, content).is_some(),
        Held::Dialogue(_) | Held::StateTree(_) | Held::Query(_) => true,
        Held::Timeline(_) | Held::Widget(_) | Held::Animation(_) => false,
    }
}

/// The content of `documents`, or none when they hold none.
pub(crate) fn gather<'a>(
    documents: impl Iterator<Item = (DocumentId, &'a Symbols)>,
) -> Result<Option<Gathered<'a>>, Refusal> {
    let held: Vec<(DocumentId, &Symbols)> = documents
        .filter(|(_, symbols)| symbols.contents.iter().any(|held| taken(symbols, held)))
        .collect();
    let Some(&(first, alone)) = held.first() else {
        return Ok(None);
    };
    let gathered = if held.len() == 1 {
        let places = alone.contents.iter();
        Gathered {
            symbols: Cow::Borrowed(alone),
            first,
            places: places.map(|held| (held.id, (first, held.id))).collect(),
            authored: BTreeMap::new(),
        }
    } else {
        merged(first, &held)?
    };
    Ok(Some(gathered))
}

/// Where each table of the game is declared with rows: by one document only.
fn owners(
    held: &[(DocumentId, &Symbols)],
) -> Result<BTreeMap<&'static str, (DocumentId, SymbolId)>, Refusal> {
    let mut owners: BTreeMap<&'static str, (DocumentId, SymbolId)> = BTreeMap::new();
    for (document, symbols) in held {
        for content in &symbols.contents {
            let filled = content.table().is_some_and(|table| !table.rows.is_empty());
            let name = table_of(symbols, content).filter(|_| filled);
            let found = TABLES.iter().find(|(table, ..)| Some(*table) == name);
            let Some(&(table, twice, _)) = found else {
                continue;
            };
            match owners.get(table) {
                Some(&(other, first)) if other != *document => {
                    let at = Origin::declaration(*document, content.id);
                    return Err(Refusal::at(Reason::GameContent(twice), at)
                        .and([Origin::declaration(other, first)]));
                }
                _ => {
                    owners.insert(table, (*document, content.id));
                }
            }
        }
    }
    Ok(owners)
}

fn merged<'a>(
    first: DocumentId,
    held: &[(DocumentId, &'a Symbols)],
) -> Result<Gathered<'a>, Refusal> {
    // The document whose table of each kind is the one of the game: the one with rows, or
    // else the first that declares it.
    let owners = owners(held)?;
    let mut chosen: BTreeMap<&str, DocumentId> = owners
        .iter()
        .map(|(table, (document, _))| (*table, *document))
        .collect();
    let ids = |symbols: &Symbols| -> Vec<SymbolId> {
        let contents = symbols.contents.iter().map(|held| held.id);
        let structures = symbols.structures.iter().map(|held| held.id);
        structures.chain(contents).collect()
    };
    let highest = held.iter().flat_map(|(_, symbols)| ids(symbols));
    let mut next = highest.map(SymbolId::number).fold(0, u32::max);
    let (mut used, mut names) = (BTreeSet::new(), BTreeMap::new());
    let mut out = Symbols::default();
    let (mut places, mut authored) = (BTreeMap::new(), BTreeMap::new());
    for (document, symbols) in held {
        let mut renamed = BTreeMap::new();
        for id in ids(symbols) {
            if !used.insert(id) {
                next = next.saturating_add(1);
                renamed.insert(id, SymbolId::new(next));
                used.insert(SymbolId::new(next));
            }
        }
        let renamed_to = |id: SymbolId| renamed.get(&id).map_or(id, |held| *held);
        let mut structures = BTreeSet::new();
        for content in symbols.contents.iter().filter(|held| taken(symbols, held)) {
            // A table with no rows says nothing that the one of the game does not.
            if let Some(table) = table_of(symbols, content)
                && *chosen.entry(table).or_insert(*document) != *document
            {
                continue;
            }
            let sort = match content.what {
                Held::Dialogue(_) => Some(DIALOGUES),
                Held::StateTree(_) => Some(TREES),
                Held::Query(_) => Some(QUERIES),
                _ => None,
            };
            if let Some(why) = sort {
                let key = (why, upper(&content.name));
                if let Some(&(other, id)) = names.get(&key)
                    && other != *document
                {
                    let at = Origin::declaration(*document, content.id);
                    return Err(Refusal::at(Reason::GameContent(why), at)
                        .and([Origin::declaration(other, id)]));
                }
                names.insert(key, (*document, content.id));
            }
            if let Some(table) = content.table() {
                structures.insert(table.of);
            }
            let mut copy = content.clone();
            copy.id = renamed_to(content.id);
            copy.renamed(&renamed_to);
            places.insert(copy.id, (*document, content.id));
            if copy.id != content.id {
                authored.insert(copy.id, content.id);
            }
            out.contents.push(copy);
        }
        for structure in symbols.structures.iter() {
            if structures.contains(&structure.id) {
                let mut copy = structure.clone();
                copy.id = renamed_to(structure.id);
                out.structures.push(copy);
            }
        }
    }
    Ok(Gathered {
        symbols: Cow::Owned(out),
        first,
        places,
        authored,
    })
}
