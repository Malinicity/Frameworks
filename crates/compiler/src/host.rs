//! What the game itself decides for the cores, as tables: how the bag is laid
//! out (`Bag`), the slots that can be worn (`Slot`), what an item grants when
//! worn or drunk (`Kit`), what a quest pays (`Reward`), and the events and
//! levels the quests listen to (`Event`, `Level`). With the items and quests
//! they become the one `content` the game installs.

use crate::dialogue::words::upper;
use crate::emit::quoted;
use crate::rows::{Rows, text, whole, yes};
use crate::written::Wrong;
mod finish;
mod kits;
mod refs;
mod rewards;
mod sign;
mod tables;

use finish::{NO_DIALOGUES, finish};
pub(crate) use refs::{admit_trees, local_rows};
pub(crate) use sign::Parts;
use sign::signed;
use tables::{Tables, rules, tables};

use visual::semantic::{Held, Symbols};

const WRONG: &str = "A field of a game rule has the wrong kind of value.";

pub(super) fn variable(name: &str) -> String {
    upper(name).to_ascii_lowercase()
}

fn count(value: usize) -> String {
    value.to_string()
}

pub(super) fn field<'a>(
    held: &'a Rows<'_>,
    at: usize,
    name: &str,
) -> Result<&'a str, &'static str> {
    let row = held.rows.get(at).ok_or(WRONG)?;
    text(held.structure, &row.value, name, WRONG)
}

pub(super) fn number(held: &Rows<'_>, at: usize, name: &str) -> Result<i64, &'static str> {
    let row = held.rows.get(at).ok_or(WRONG)?;
    whole(held.structure, &row.value, name, WRONG)
}

fn flag(held: &Rows<'_>, at: usize, name: &str) -> Result<bool, &'static str> {
    let row = held.rows.get(at).ok_or(WRONG)?;
    yes(held.structure, &row.value, name, WRONG)
}

pub(super) fn names<'a>(held: &'a Option<Rows<'_>>) -> Vec<&'a str> {
    held.iter()
        .flat_map(|held| held.rows.iter().map(|row| &*row.name))
        .collect()
}

pub(super) fn known(list: &[&str], name: &str, lacks: &'static str) -> Result<(), &'static str> {
    if name.is_empty() || list.contains(&name) {
        Ok(())
    } else {
        Err(lacks)
    }
}

/// Where a name must be, when the document has the table that would list it.
pub(super) fn listed(
    held: &Option<Rows<'_>>,
    name: &str,
    lacks: &'static str,
) -> Result<(), &'static str> {
    if held.is_none() {
        return Ok(());
    }
    known(&names(held), name, lacks)
}

pub(super) fn tag(name: &str) -> String {
    ["table.find(", &quoted(name), ")?"].concat()
}

pub(super) fn effect(name: &str) -> String {
    [
        "std::rc::Rc::clone(library.find_effect(",
        &quoted(name),
        ")?)",
    ]
    .concat()
}

pub(super) fn ability(name: &str) -> String {
    [
        "std::rc::Rc::clone(library.find_ability(",
        &quoted(name),
        ")?)",
    ]
    .concat()
}

fn array(items: &[String]) -> String {
    ["[", &items.join(", "), "]"].concat()
}

pub(super) fn list(items: &[String]) -> String {
    if items.is_empty() {
        String::from("Vec::new()")
    } else {
        ["vec![", &items.join(", "), "]"].concat()
    }
}

pub(super) fn one(name: &str, make: fn(&str) -> String) -> Vec<String> {
    if name.is_empty() {
        Vec::new()
    } else {
        Vec::from([make(name)])
    }
}

const SEVERAL: &str = "A document holds one table of each kind of game rule.";

/// The content of a game and, when its rows use a name of an absent table, what it lacks.
pub(crate) type Host = (String, Option<&'static str>);

/// The events and levels the quests name, and the levels that follow the game.
fn keys(held: &Tables<'_>) -> Result<String, &'static str> {
    let mut events = Vec::new();
    for (at, row) in held
        .events
        .iter()
        .flat_map(|held| held.rows.iter().enumerate())
    {
        let by = held.events.as_ref().ok_or(WRONG)?;
        let by = field(by, at, "Tag")?;
        held.listed(
            &held.tags,
            by,
            "An event names a tag that is not in the table of tags.",
        )?;
        let key = if by.is_empty() {
            ["LOCAL_EVENT_", &count(at), "?"].concat()
        } else {
            ["quest_core::gas::Bridge::event_key(", &tag(by), ")"].concat()
        };
        events.push(["(", &quoted(&row.name), ", ", &key, ")"].concat());
    }
    let (mut levels, mut items, mut attributes, mut tags) =
        (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    let item_names = names(&held.items);
    for (at, row) in held
        .levels
        .iter()
        .flat_map(|held| held.rows.iter().enumerate())
    {
        let by = held.levels.as_ref().ok_or(WRONG)?;
        let (source, name) = (number(by, at, "Source")?, field(by, at, "Name")?);
        let key = ["quest_core::LevelKey(", &count(at), ")"].concat();
        levels.push(["(", &quoted(&row.name), ", ", &key, ")"].concat());
        let pair = |value: String| ["(", &value, ", ", &key, ")"].concat();
        match source {
            0 => {}
            1 => {
                known(
                    &item_names,
                    name,
                    "A level follows an item that is not in the table of items.",
                )?;
                items.push(pair(upper(name)));
            }
            2 => attributes.push(pair(upper(name))),
            3 => {
                held.listed(
                    &held.tags,
                    name,
                    "A level follows a tag that is not in the table of tags.",
                )?;
                tags.push(pair(quoted(name)));
            }
            _ => {
                return Err(
                    "The source of a level is 0 (none), 1 (item), 2 (attribute) or 3 (tag).",
                );
            }
        }
    }
    let typed =
        |what: &str, entries: &[String]| ["    let ", what, " = ", &list(entries), ";\n"].concat();
    let keys = |table: &Option<Rows<'_>>, one: fn(&str) -> String| -> Vec<String> {
        table
            .iter()
            .flat_map(|held| held.rows.iter().map(|row| one(&row.name)))
            .collect()
    };
    let mut out = typed("events: Vec<(&'static str, quest_core::EventKey)>", &events);
    out.push_str(
        &[
            "    let keys = dialogue_core::bridge::Keys {\n        tags: ",
            &list(&keys(&held.tags, tag)),
            ",\n        abilities: ",
            &list(&keys(&held.abilities, ability)),
            ",\n    };\n",
        ]
        .concat(),
    );
    out.push_str(&typed(
        "levels: Vec<(&'static str, quest_core::LevelKey)>",
        &levels,
    ));
    out.push_str(&typed("item_levels", &items));
    out.push_str(&typed("attribute_levels", &attributes));
    out.push_str(&typed(
        "tag_levels: Vec<(&'static str, quest_core::LevelKey)>",
        &tags,
    ));
    Ok(out)
}

/// The names of the dialogues of the document, in the order they are numbered.
/// How many numbers kept for good the dialogues of the document use together.
fn kept(symbols: &Symbols) -> usize {
    symbols
        .contents
        .iter()
        .filter_map(|held| match &held.what {
            Held::Dialogue(dialogue) => Some(dialogue.kept()),
            _ => None,
        })
        .fold(0, usize::max)
}

fn talks(symbols: &Symbols) -> Vec<&str> {
    symbols
        .contents
        .iter()
        .filter(|held| matches!(&held.what, Held::Dialogue(_)))
        .map(|held| &*held.name)
        .collect()
}

pub(crate) fn host(symbols: &Symbols, parts: &Parts<'_>) -> Result<Option<Host>, Wrong> {
    let Some(held) = tables(symbols)? else {
        return Ok(None);
    };
    refs::admit(symbols, &held)?;
    let dialogues = talks(symbols);
    let (rules, kits, rewards, keys) = (
        rules(&held)?,
        kits::kits(&held)?,
        rewards::rewards(&held)?,
        keys(&held)?,
    );
    refs::quest_rows(symbols, &held)?;
    let kept = kept(symbols);
    let items = signed(
        "item-v1",
        &[parts.items.map_or("", |text| text), &rules, &kits],
    );
    let quests = signed(
        "quest-v1",
        &[parts.quests.map_or("", |text| text), &rewards, &keys],
    );
    let memory = signed(
        "memory-v1",
        &[
            parts.dialogues.map_or("", |text| text),
            &kept.to_string(),
            &keys,
        ],
    );
    let catalog = parts.items.map_or(
        "inventory_core::CatalogBuilder::new().build()",
        |_| "catalog()?",
    );
    let body = [
        &rules,
        "    let catalog = std::rc::Rc::new(",
        catalog,
        ".with_schema(",
        &items,
        "));\n",
        &kits,
        &kits::kept(&held)?,
        &rewards,
        &keys,
        &finish(&held, parts, &dialogues, kept, [&quests, &memory])?,
    ]
    .concat();
    let mut out = String::new();
    if dialogues.is_empty() {
        out.push_str(NO_DIALOGUES);
    }
    out.push_str(&refs::local_events(&held));
    // The game denies warnings: what the rows leave unused is named as unused.
    let library = if body.contains("library.find_") {
        "library"
    } else {
        "_library"
    };
    let table = if body.contains("table.find(") {
        "table"
    } else {
        "_table"
    };
    out.push_str(
        &[
            "pub fn content(\n    ",
            library,
            ": &gas_core::library::Library,\n    ",
            table,
            ": &gas_core::tags::TagTable,\n) -> Option<rpg_godot::Content> {\n",
            &body,
        ]
        .concat(),
    );
    Ok(Some((out, held.undeclared.get())))
}
