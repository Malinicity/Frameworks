//! What the game itself decides for the cores, as tables: how the bag is laid
//! out (`Bag`), the slots that can be worn (`Slot`), what an item grants when
//! worn or drunk (`Kit`), what a quest pays (`Reward`), and the events and
//! levels the quests listen to (`Event`, `Level`). With the items and quests
//! they become the one `content` the game installs.

use crate::dialogue::words::upper;
use crate::emit::quoted;
use crate::rows::{Rows, rows, text, whole, yes};
mod kits;
mod rewards;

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

pub(super) struct Tables<'a> {
    pub(super) items: Rows<'a>,
    pub(super) bag: Rows<'a>,
    pub(super) slots: Option<Rows<'a>>,
    pub(super) kits: Option<Rows<'a>>,
    pub(super) rewards: Option<Rows<'a>>,
    pub(super) events: Option<Rows<'a>>,
    pub(super) levels: Option<Rows<'a>>,
    pub(super) tags: Option<Rows<'a>>,
    pub(super) effects: Option<Rows<'a>>,
    pub(super) abilities: Option<Rows<'a>>,
}

const SEVERAL: &str = "A document holds one table of each kind of game rule.";

fn tables(symbols: &Symbols) -> Result<Option<Tables<'_>>, &'static str> {
    let (items, bag) = (
        rows(symbols, "Item", SEVERAL)?,
        rows(symbols, "Bag", SEVERAL)?,
    );
    let whole = matches!((&items, &bag), (Some(items), Some(bag)) if !items.rows.is_empty() && !bag.rows.is_empty());
    if !whole {
        // Rows that no item or bag stands under are not dropped in silence.
        let orphan = ["Slot", "Kit", "Reward", "Event", "Level"].into_iter().any(
            |name| matches!(rows(symbols, name, SEVERAL), Ok(Some(held)) if !held.rows.is_empty()),
        );
        return if orphan {
            Err(
                "Rows of Slot, Kit, Reward, Event or Level need a table of Item and of Bag with rows.",
            )
        } else {
            Ok(None)
        };
    }
    let (Some(items), Some(bag)) = (items, bag) else {
        return Ok(None);
    };
    Ok(Some(Tables {
        items,
        bag,
        slots: rows(symbols, "Slot", SEVERAL)?,
        kits: rows(symbols, "Kit", SEVERAL)?,
        rewards: rows(symbols, "Reward", SEVERAL)?,
        events: rows(symbols, "Event", SEVERAL)?,
        levels: rows(symbols, "Level", SEVERAL)?,
        tags: rows(symbols, "Tag", SEVERAL)?,
        effects: rows(symbols, "Effect", SEVERAL)?,
        abilities: rows(symbols, "Ability", SEVERAL)?,
    }))
}

fn rules(held: &Tables<'_>) -> Result<String, &'static str> {
    let wide = u8::try_from(number(&held.bag, 0, "Width")?);
    let high = u8::try_from(number(&held.bag, 0, "Height")?);
    let (Ok(wide), Ok(high)) = (wide, high) else {
        return Err("The width and height of the bag are whole numbers from 1 to 64.");
    };
    if !(1..=64).contains(&wide) || !(1..=64).contains(&high) {
        return Err("The width and height of the bag are whole numbers from 1 to 64.");
    }
    let turn = flag(&held.bag, 0, "MayTurn")?;
    let capacity = u32::try_from(number(&held.bag, 0, "Capacity")?)
        .map_err(|_| "The capacity of the bag is zero (no limit) or a mass.")?;
    let most = u16::try_from(number(&held.bag, 0, "MaxItems")?)
        .ok()
        .filter(|most| *most > 0)
        .ok_or("The bag holds at least one item.")?;
    let capacity = if capacity == 0 {
        String::from("None")
    } else {
        ["Some(inventory_core::Mass(", &capacity.to_string(), "))"].concat()
    };
    Ok([
        "    let rules = inventory_core::Rules {\n        grid: Some(inventory_core::Grid { width: ",
        &wide.to_string(),
        ", height: ",
        &high.to_string(),
        ", may_turn: ",
        &turn.to_string(),
        " }),\n        capacity: ",
        &capacity,
        ",\n        max_items: ",
        &most.to_string(),
        ",\n    };\n",
    ]
    .concat())
}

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
        listed(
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
    let item_names: Vec<&str> = held.items.rows.iter().map(|row| &*row.name).collect();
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
                listed(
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

pub fn host(symbols: &Symbols) -> Result<Option<String>, &'static str> {
    let Some(held) = tables(symbols)? else {
        return Ok(None);
    };
    let quest = rows(symbols, "Quest", SEVERAL)?;
    let quests = names(&quest);
    if quests.is_empty() {
        return Ok(None);
    }
    let dialogues = talks(symbols);
    let mut out = String::new();
    if dialogues.is_empty() {
        out.push_str(NO_DIALOGUES);
    }
    out.push_str(&local_events(&held));
    out.push_str("pub fn content(\n    library: &gas_core::library::Library,\n    table: &gas_core::tags::TagTable,\n) -> Option<rpg_godot::Content> {\n");
    out.push_str(&rules(&held)?);
    out.push_str("    let catalog = std::rc::Rc::new(catalog()?);\n");
    out.push_str(&kits::kits(&held)?);
    out.push_str(&rewards::rewards(&held)?);
    out.push_str(&keys(&held)?);
    out.push_str(&finish(&held, &dialogues, kept(symbols))?);
    Ok(Some(out))
}

const NO_DIALOGUES: &str = "struct NoDialogues;

impl dialogue_core::Library for NoDialogues {
    fn script(&self, _: dialogue_core::DialogueId) -> Option<&dyn dialogue_core::Script> {
        None
    }
}

";

fn finish(held: &Tables<'_>, dialogues: &[&str], kept: usize) -> Result<String, &'static str> {
    let rewards: Vec<String> = held
        .rewards
        .iter()
        .flat_map(|held| held.rows.iter())
        .map(|row| {
            let name = variable(&row.name);
            ["(", &quoted(&row.name), ", ", &name, ")"].concat()
        })
        .collect();
    let slots: Vec<String> = held
        .slots
        .iter()
        .flat_map(|held| held.rows.iter().enumerate())
        .map(|(at, row)| {
            [
                "(",
                &quoted(&row.name),
                ", inventory_core::SlotId::new(",
                &count(at),
                ")?)",
            ]
            .concat()
        })
        .collect();
    let talks: Vec<String> = dialogues
        .iter()
        .map(|name| {
            [
                "rpg_godot::Talk { name: ",
                &quoted(name),
                ", id: ",
                &upper(name),
                ", entry: dialogue_core::StateId(0) }",
            ]
            .concat()
        })
        .collect();
    let shape: Vec<String> = dialogues
        .iter()
        .map(|name| ["(", &upper(name), ", ", &upper(name), "_STATES)"].concat())
        .collect();
    let scripts = if dialogues.is_empty() {
        "NoDialogues"
    } else {
        "Dialogues"
    };
    Ok([
        "    let book = book(&Names {\n        events: &events,\n        levels: &levels,\n        rewards: &",
        &array(&rewards),
        ",\n    })?;\n    Some(rpg_godot::Content {\n        catalog,\n        rules,\n        items: ITEMS.to_vec(),\n        slots: ",
        &list(&slots),
        ",\n        kits,\n        book: std::rc::Rc::new(book),\n        quests: QUESTS.to_vec(),\n        events,\n        levels,\n        rewards,\n        item_levels,\n        attribute_levels,\n        tag_levels,\n        scripts: Box::new(",
        scripts,
        "),\n        talks: ",
        &list(&talks),
        ",\n        memory_vars: ",
        &kept.to_string(),
        ",\n        memory_shape: ",
        &list(&shape),
        ",\n        keys,\n    })\n}\n",
    ]
    .concat())
}

/// The key of each event the game names by row alone, made by the one function
/// that makes it, so that no row meets the key of a tag.
fn local_events(held: &Tables<'_>) -> String {
    let mut out = String::new();
    for (at, _) in held
        .events
        .iter()
        .flat_map(|held| held.rows.iter().enumerate())
    {
        let by = held
            .events
            .as_ref()
            .and_then(|events| field(events, at, "Tag").ok());
        if by.is_some_and(str::is_empty) {
            out.push_str(
                &[
                    "const LOCAL_EVENT_",
                    &count(at),
                    ": Option<quest_core::EventKey> = quest_core::gas::Bridge::local_event(",
                    &count(at),
                    ");\n",
                ]
                .concat(),
            );
        }
    }
    if !out.is_empty() {
        out.push('\n');
    }
    out
}

/// For each event row of a document that installs its game: whether the game names it by its
/// row alone. `None` when the document is a fragment, where a key is only a number.
pub(crate) fn local_rows(symbols: &Symbols) -> Option<Vec<bool>> {
    let held = tables(symbols).ok().flatten()?;
    if names(&rows(symbols, "Quest", SEVERAL).ok().flatten()).is_empty() {
        return None;
    }
    let events = held.events.as_ref()?;
    Some(
        (0..events.rows.len())
            .map(|at| field(events, at, "Tag").is_ok_and(str::is_empty))
            .collect(),
    )
}
