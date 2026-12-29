//! How the content ends: the book of quests, the dialogues and the value the game installs.

use super::saves::Saves;
use super::{Parts, Tables, array, count, list, variable};
use crate::dialogue::words::upper;
use crate::emit::quoted;

pub(super) const NO_DIALOGUES: &str = "struct NoDialogues;

impl dialogue_core::Library for NoDialogues {
    fn script(&self, _: dialogue_core::DialogueId) -> Option<&dyn dialogue_core::Script> {
        None
    }
}

";

/// The sections of items and quests are only there for a document that has them: the
/// content names what they wrote, or holds nothing.
pub(super) fn finish(
    held: &Tables<'_>,
    parts: &Parts<'_>,
    dialogues: &[&str],
    kept: usize,
    saves: &Saves,
    [quests, texts, memory]: [&str; 3],
) -> Result<String, &'static str> {
    let rewards: Vec<String> = held
        .rewards
        .iter()
        .flat_map(|held| held.rows.iter())
        .map(|row| {
            let name = variable(&row.name);
            ["(", &quoted(&row.name), ", ", &name, ")"].concat()
        })
        .collect();
    let book = if parts.quests.is_some() {
        [
            "    let book = book(&Names {\n        events: &events,\n        levels: &levels,\n        rewards: &",
            &array(&rewards),
            ",\n    })?\n    .with_schema(",
        ]
        .concat()
    } else {
        String::from(
            "    let book = quest_core::BookBuilder::new()\n    .build()\n    .ok()?\n    .with_schema(",
        )
    };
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
        "RememberedDialogues"
    };
    let items = parts.items.map_or("Vec::new()", |_| "ITEMS.to_vec()");
    let named = parts.quests.map_or("Vec::new()", |_| "QUESTS.to_vec()");
    Ok([
        &book,
        quests,
        ")",
        &saves.book,
        texts,
        ";\n    Some(rpg_godot::Content {\n        catalog,\n        rules,\n        items: ",
        items,
        ",\n        slots: ",
        &list(&slots),
        ",\n        kits,\n        book: std::rc::Rc::new(book),\n        quests: ",
        named,
        ",\n        events,\n        levels,\n        rewards,\n        item_levels,\n        attribute_levels,\n        tag_levels,\n        scripts: Box::new(",
        scripts,
        "),\n        talks: ",
        &list(&talks),
        ",\n        memory_vars: ",
        &kept.to_string(),
        ",\n        memory_shape: ",
        &list(&shape),
        ",\n        memory_schema: ",
        memory,
        ",\n        keys,\n    })\n}\n",
    ]
    .concat())
}
