//! What lets a saved record load after the content changes: the names of the objectives, the
//! identity of every point a dialogue presents, and the rows of the table `Moved`, which say
//! where a name that is gone went. None of it is part of a signature of the content.

use super::SEVERAL;
use super::sign::literal;
use crate::dialogue::points::identities;
use crate::dialogue::words::upper;
use crate::emit::quoted;
use crate::quests::objective_names;
use crate::relations::lacks;
use crate::rows::{rows, text};
use visual::semantic::relations::{Target, relation};
use visual::semantic::{Beat, Held, Symbols};

/// One row of `Moved`: what its Class says it renames or removes.
struct Moved<'a> {
    to: Target,
    old: &'a str,
    new: &'a str,
}

/// Whether a record that holds two things that became one is refused as damaged.
fn single(to: Target) -> bool {
    matches!(to, Target::Row("Slot" | "Quest" | "Objective"))
}

/// Refuses a row that would not do what it says.
fn admit(all: &[Moved<'_>], present: impl Fn(Target) -> Vec<String>) -> Result<(), &'static str> {
    for (at, row) in all.iter().enumerate() {
        let have = present(row.to);
        let has = |name: &str| have.iter().any(|held| held == name);
        if row.old.is_empty() {
            return Err("A moved row needs the old name.");
        }
        if has(row.old) {
            return Err(
                "A moved row names an old name that the content still has, so it would do nothing.",
            );
        }
        let others = all.iter().take(at).filter(|other| other.to == row.to);
        for other in others {
            if other.old == row.old {
                return Err("Two moved rows have one old name.");
            }
            if single(row.to) && !row.new.is_empty() && other.new == row.new {
                return Err(
                    "Two moved rows join two slots, quests or objectives into one, and a saved game that holds both could not be loaded.",
                );
            }
        }
        // A name that moved again is followed; rows that go in a circle reach nothing.
        let mut name = row.new;
        let mut steps = 0;
        while !name.is_empty() && !has(name) {
            let next = all
                .iter()
                .find(|other| other.to == row.to && other.old == name);
            let (Some(next), true) = (next, steps < all.len()) else {
                return Err(lacks("Moved", "New"));
            };
            name = next.new;
            steps += 1;
        }
    }
    Ok(())
}

fn moved<'a>(symbols: &'a Symbols, dialogues: &[&str]) -> Result<Vec<Moved<'a>>, &'static str> {
    let wrong = "A field of a moved row has the wrong kind of value.";
    let Some(table) = rows(symbols, "Moved", SEVERAL)? else {
        return Ok(Vec::new());
    };
    let classes = relation("Moved", "New").ok_or(wrong)?;
    let all = table
        .rows
        .iter()
        .map(|row| {
            let said = |name| text(table.structure, &row.value, name, wrong);
            let link = classes.worded(said("Class")?).ok_or(
                "The Class of a moved row is Item, Slot, Quest, Objective, Level, Dialogue or Bag.",
            )?;
            Ok(Moved {
                to: link.to,
                old: said("Old")?,
                new: said("New")?,
            })
        })
        .collect::<Result<Vec<_>, &'static str>>()?;
    let mut present = Vec::new();
    for row in &all {
        let Target::Row(of) = row.to else {
            continue;
        };
        if let Some(rows) = rows(symbols, of, SEVERAL)? {
            present.extend(rows.rows.iter().map(|held| (of, &*held.name)));
        }
    }
    admit(&all, |to| match to {
        Target::Row(of) => present
            .iter()
            .filter(|held| held.0 == of)
            .map(|held| String::from(held.1))
            .collect(),
        _ => dialogues.iter().copied().map(String::from).collect(),
    })?;
    Ok(all)
}

/// The rows of one class as the pairs a core takes, empty when there are none.
fn pairs(all: &[Moved<'_>], to: Target) -> String {
    let found: Vec<String> = all
        .iter()
        .filter(|row| row.to == to)
        .map(|row| ["(", &quoted(row.old), ", ", &quoted(row.new), ")"].concat())
        .collect();
    found.join(", ")
}

fn call(all: &[Moved<'_>], to: Target, method: &str) -> String {
    let found = pairs(all, to);
    if found.is_empty() {
        String::new()
    } else {
        [".", method, "(&[", &found, "])"].concat()
    }
}

/// The name of every objective of every quest, as a call chained on the book.
fn objectives(symbols: &Symbols) -> Result<String, &'static str> {
    let listed: Vec<String> = objective_names(symbols)?
        .into_iter()
        .map(|(quest, own)| {
            let own: Vec<String> = own.into_iter().map(quoted).collect();
            ["(", &upper(quest), ", &[", &own.join(", "), "])"].concat()
        })
        .collect();
    if listed.is_empty() {
        return Ok(String::new());
    }
    Ok([
        "\n    .with_objective_names(&[",
        &listed.join(", "),
        "])\n    .ok()?",
    ]
    .concat())
}

/// The library the game installs: the scripts, what each point of them is called, and the
/// dialogues that moved. It stands apart from the scripts so their signature does not change.
fn library(symbols: &Symbols, all: &[Moved<'_>]) -> String {
    let mut arms = String::new();
    for content in &symbols.contents {
        let Held::Dialogue(dialogue) = &content.what else {
            continue;
        };
        let points: Vec<String> = identities(dialogue)
            .into_iter()
            .map(|(state, identity)| {
                [
                    "(dialogue_core::StateId(",
                    &state.to_string(),
                    "), ",
                    &literal(identity),
                    ")",
                ]
                .concat()
            })
            .collect();
        if !points.is_empty() {
            arms.push_str(
                &[
                    "            ",
                    &upper(&content.name),
                    " => &[",
                    &points.join(", "),
                    "],\n",
                ]
                .concat(),
            );
        }
    }
    let points = if arms.is_empty() {
        String::new()
    } else {
        [
            "\n    fn points(&self, id: dialogue_core::DialogueId) -> &[(dialogue_core::StateId, u64)] {\n        match id {\n",
            &arms,
            "            _ => &[],\n        }\n    }\n",
        ]
        .concat()
    };
    let calls = calls(symbols);
    let gone = pairs(all, Target::Dialogue);
    let gone = if gone.is_empty() {
        String::new()
    } else {
        [
            "\n    fn moved(&self) -> &[(&str, &str)] {\n        &[",
            &gone,
            "]\n    }\n",
        ]
        .concat()
    };
    [
        "struct RememberedDialogues;

impl dialogue_core::Library for RememberedDialogues {
    fn script(&self, id: dialogue_core::DialogueId) -> Option<&dyn dialogue_core::Script> {
        dialogue_core::Library::script(&Dialogues, id)
    }
",
        &points,
        &calls,
        &gone,
        "}\n\n",
    ]
    .concat()
}

/// The dialogues each one calls, which share its numbered slots. Written here
/// and not with the dialogue, so what a save is signed with does not change.
fn calls(symbols: &Symbols) -> String {
    let held = symbols.contents.iter();
    let dialogues: Vec<_> = held
        .filter_map(|held| Some((held.id, &held.name, held.dialogue()?)))
        .collect();
    let mut arms = String::new();
    for (_, name, dialogue) in &dialogues {
        let called: Vec<String> = dialogue
            .beats
            .iter()
            .filter_map(|beat| match beat {
                Beat::Call { dialogue, .. } => *dialogue,
                _ => None,
            })
            .filter_map(|id| dialogues.iter().find(|(held, ..)| *held == id))
            .map(|(_, called, _)| upper(called))
            .collect();
        if !called.is_empty() {
            let called = called.join(", ");
            arms.push_str(&["            ", &upper(name), " => &[", &called, "],\n"].concat());
        }
    }
    if arms.is_empty() {
        return String::new();
    }
    [
        "\n    fn calls(&self, id: dialogue_core::DialogueId) -> &[dialogue_core::DialogueId] {\n        match id {\n",
        &arms,
        "            _ => &[],\n        }\n    }\n",
    ]
    .concat()
}

pub(super) struct Saves {
    /// Chained on the catalog.
    pub catalog: String,
    /// Chained on the book.
    pub book: String,
    /// The library of dialogues the game installs, when it has dialogues.
    pub library: Option<String>,
}

pub(super) fn saves(symbols: &Symbols, dialogues: &[&str]) -> Result<Saves, &'static str> {
    let all = moved(symbols, dialogues)?;
    let catalog = [
        call(&all, Target::Row("Item"), "with_moved_items"),
        call(&all, Target::Row("Slot"), "with_moved_slots"),
        call(&all, Target::Row("Bag"), "with_moved_bags"),
    ]
    .concat();
    let book = [
        objectives(symbols)?,
        call(&all, Target::Row("Quest"), "with_moved_quests"),
        call(&all, Target::Row("Objective"), "with_moved_objectives"),
        call(&all, Target::Row("Level"), "with_moved_levels"),
    ]
    .concat();
    Ok(Saves {
        catalog,
        book,
        library: (!dialogues.is_empty()).then(|| library(symbols, &all)),
    })
}
