//! The words a player reads of the quests: the columns `Title` and `Description`
//! of `Quest` and `Text` of `Objective`, each optional.

use super::{of, rows};
use crate::emit::quoted;
use crate::rows::{has, text};
use visual::graph::Literal;
use visual::semantic::{Structure, Symbols};

/// The words of a row in `field`; nothing in a table made without that column.
fn words<'a>(
    structure: &'a Structure,
    row: &'a Literal,
    field: &str,
    wrong: &'static str,
) -> Result<&'a str, &'static str> {
    if has(structure, field) {
        text(structure, row, field, wrong)
    } else {
        Ok("")
    }
}

/// The titles, descriptions and objective texts of the quests, as a call chained on the book;
/// nothing for a document that writes none. It stays out of what `quests` writes, which saved
/// journals are signed with: rewording a quest refuses no save.
pub(crate) fn texts(symbols: &Symbols) -> Result<String, &'static str> {
    let Some(quest) = rows(symbols, "Quest")? else {
        return Ok(String::new());
    };
    let goals = rows(symbols, "Objective")?;
    let names: Vec<&str> = quest.rows.iter().map(|row| &*row.name).collect();
    let mut entries = String::new();
    for (at, row) in quest.rows.iter().enumerate() {
        let title = words(
            quest.structure,
            &row.value,
            "Title",
            "Title of a quest is text.",
        )?;
        let description = words(
            quest.structure,
            &row.value,
            "Description",
            "Description of a quest is text.",
        )?;
        let objectives = of(&goals, &names, &row.name)?
            .into_iter()
            .map(|(structure, row)| {
                words(
                    structure,
                    &row.value,
                    "Text",
                    "Text of an objective is text.",
                )
            })
            .collect::<Result<Vec<_>, _>>()?;
        if title.is_empty() && description.is_empty() && objectives.iter().all(|w| w.is_empty()) {
            continue;
        }
        let objectives: Vec<String> = objectives.into_iter().map(quoted).collect();
        entries.push_str(
            &[
                "\n        quest_core::QuestText { quest: quest_core::QuestId(",
                &at.to_string(),
                "), title: ",
                &quoted(title),
                ", description: ",
                &quoted(description),
                ", objectives: &[",
                &objectives.join(", "),
                "] },",
            ]
            .concat(),
        );
    }
    if entries.is_empty() {
        return Ok(entries);
    }
    Ok(["\n    .with_texts(&[", &entries, "\n    ])\n    .ok()?"].concat())
}
