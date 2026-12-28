//! The quests of a game: the rows of four tables, written as the book of the
//! quest core. `Quest` holds one row per quest, numbered by the order of the
//! rows; `Objective`, `Requirement` and `Failure` hold what each quest asks,
//! naming it by the row of the quest, in the order of their own rows. The
//! events, levels and rewards they name are the game's: the book takes them
//! by name when it is built. The words a player reads are optional columns,
//! written apart from the book.

use crate::dialogue::words::upper;
use crate::emit::quoted;
use crate::relations::{self, lacks};
use crate::rows::{float, table, text, whole, yes};
use visual::graph::Literal;
use visual::semantic::relations::Target;
use visual::semantic::{Row, Structure, Symbols, Table};

mod texts;

pub(crate) use texts::texts;

const NAMES: &str = "A quest, objective, requirement or failure needs a name.";
const TARGET: &str = "Target of an objective is a whole number from 1.";
/// The bound of the quest core, which counts no more in one quest.
const MAX_OBJECTIVES: usize = 16;

struct Rows<'a> {
    structure: &'a Structure,
    rows: &'a [Row],
}

fn rows<'a>(symbols: &'a Symbols, name: &str) -> Result<Option<Rows<'a>>, &'static str> {
    let found = table(
        symbols,
        name,
        "A document holds one table of each kind of quest row.",
    )?;
    Ok(found.map(|(structure, table): (&Structure, &Table)| Rows {
        structure,
        rows: &table.rows,
    }))
}

fn quest_of(quests: &[&str], name: &str) -> Result<usize, &'static str> {
    quests
        .iter()
        .position(|known| *known == name)
        .ok_or_else(|| lacks("Objective", "Quest"))
}

fn small(value: i64, wrong: &'static str) -> Result<i32, &'static str> {
    i32::try_from(value).map_err(|_| wrong)
}

fn seconds(value: f64) -> Result<Option<String>, &'static str> {
    if value < 0.0 {
        return Err("A time is zero (none) or a number of seconds.");
    }
    if value == 0.0 {
        return Ok(None);
    }
    let mut shown = value.to_string();
    if !shown.contains(['.', 'e', 'E']) {
        shown.push_str(".0");
    }
    Ok(Some(shown))
}

fn named(name: &str) -> Result<&str, &'static str> {
    if name.is_empty() {
        Err(NAMES)
    } else {
        Ok(name)
    }
}

fn objective(structure: &Structure, row: &Literal) -> Result<String, &'static str> {
    let key = named(text(
        structure,
        row,
        "Name",
        "Name of an objective is text.",
    )?)?;
    let goal = whole(
        structure,
        row,
        "Goal",
        "Goal of an objective is 0 (event), 1 (level) or 2 (level kept once reached).",
    )?;
    let target = small(whole(structure, row, "Target", TARGET)?, TARGET)?;
    if target < 1 {
        return Err(TARGET);
    }
    let goal = match goal {
        0 => [
            "quest_core::Goal::Event(find(names.events, ",
            &quoted(key),
            ")?)",
        ]
        .concat(),
        1 | 2 => [
            "quest_core::Goal::Level { key: find(names.levels, ",
            &quoted(key),
            ")?, latch: ",
            if goal == 2 { "true" } else { "false" },
            " }",
        ]
        .concat(),
        _ => {
            return Err(
                "Goal of an objective is 0 (event), 1 (level) or 2 (level kept once reached).",
            );
        }
    };
    let optional = yes(
        structure,
        row,
        "Optional",
        "Optional of an objective is true or false.",
    )?;
    let hidden = yes(
        structure,
        row,
        "Hidden",
        "Hidden of an objective is true or false.",
    )?;
    Ok([
        "quest_core::ObjectiveDef { goal: ",
        &goal,
        ", target: ",
        &target.to_string(),
        ", optional: ",
        if optional { "true" } else { "false" },
        ", hidden: ",
        if hidden { "true" } else { "false" },
        " }",
    ]
    .concat())
}

/// What a requirement or a failure asks; `kind` 0 is the quest or the event, 1 a level.
fn asked(
    structure: &Structure,
    row: &Literal,
    quests: &[&str],
    of_quest: bool,
) -> Result<String, &'static str> {
    let wrong = "Kind of a requirement or failure is 0 or 1.";
    let name = named(text(
        structure,
        row,
        "Name",
        "Name of a requirement or failure is text.",
    )?)?;
    let at_least = small(
        whole(
            structure,
            row,
            "AtLeast",
            "AtLeast of a requirement or failure is a whole number.",
        )?,
        "AtLeast of a requirement or failure is a whole number.",
    )?;
    let level = [
        "{ key: find(names.levels, ",
        &quoted(name),
        ")?, at_least: ",
        &at_least.to_string(),
        " }",
    ]
    .concat();
    match (whole(structure, row, "Kind", wrong)?, of_quest) {
        (0, true) => {
            quest_of(quests, name)?;
            Ok(["quest_core::Condition::Quest(", &upper(name), ")"].concat())
        }
        (0, false) => Ok([
            "quest_core::Failure::Event(find(names.events, ",
            &quoted(name),
            ")?)",
        ]
        .concat()),
        (1, true) => Ok(["quest_core::Condition::Level ", &level].concat()),
        (1, false) => Ok(["quest_core::Failure::Level ", &level].concat()),
        _ => Err(wrong),
    }
}

/// The source of the book, or `None` when the document has no table of quests.
pub fn quests(symbols: &Symbols) -> Result<Option<String>, &'static str> {
    let (quest, goals, needs, fails) = (
        rows(symbols, "Quest")?,
        rows(symbols, "Objective")?,
        rows(symbols, "Requirement")?,
        rows(symbols, "Failure")?,
    );
    let Some(quest) = quest else {
        return if goals.is_some() || needs.is_some() || fails.is_some() {
            Err("Objectives, requirements and failures need a table of quests.")
        } else {
            Ok(None)
        };
    };
    let names: Vec<&str> = quest.rows.iter().map(|row| &*row.name).collect();
    if names.is_empty() {
        return Ok(None);
    }
    // The quest each row belongs to, and the one it requires, is a row of the table.
    for held in [&goals, &needs, &fails].into_iter().flatten() {
        relations::admit(symbols, held.structure, held.rows, |link| {
            link.to == Target::Row("Quest")
        })?;
    }
    let mut out = String::new();
    for (at, name) in names.iter().enumerate() {
        named(name)?;
        out.push_str(
            &[
                "pub const ",
                &upper(name),
                ": quest_core::QuestId = quest_core::QuestId(",
                &at.to_string(),
                ");\n",
            ]
            .concat(),
        );
    }
    out.push_str(
        &[
            "pub const QUESTS: [(&str, quest_core::QuestId); ",
            &names.len().to_string(),
            "] = [\n",
        ]
        .concat(),
    );
    for name in &names {
        out.push_str(&["    (", &quoted(name), ", ", &upper(name), "),\n"].concat());
    }
    out.push_str("];\n\n");
    out.push_str(PRELUDE);
    for (at, row) in quest.rows.iter().enumerate() {
        out.push_str(&definition(
            &quest,
            at,
            &row.value,
            &names,
            [&goals, &needs, &fails],
        )?);
    }
    if circular(&required(&needs, &names)?) {
        return Err("The requirements of quests cannot go in a circle.");
    }
    out.push_str("    book.build().ok()\n}\n");
    Ok(Some(out))
}

/// The quests each quest requires, by their numbers.
fn required(needs: &Option<Rows<'_>>, names: &[&str]) -> Result<Vec<Vec<usize>>, &'static str> {
    let wrong = "A requirement field has the wrong kind of value.";
    let mut required = vec![Vec::new(); names.len()];
    for (at, name) in names.iter().enumerate() {
        for (structure, row) in of(needs, names, name)? {
            let row = &row.value;
            if whole(structure, row, "Kind", wrong)? == 0
                && let Some(list) = required.get_mut(at)
            {
                list.push(quest_of(names, text(structure, row, "Name", wrong)?)?);
            }
        }
    }
    Ok(required)
}

/// Whether some quest can never be offered, as it waits for itself.
fn circular(required: &[Vec<usize>]) -> bool {
    let mut open = vec![true; required.len()];
    loop {
        let mut moved = false;
        for (at, needs) in required.iter().enumerate() {
            if open.get(at) == Some(&true)
                && needs.iter().all(|need| open.get(*need) == Some(&false))
                && let Some(held) = open.get_mut(at)
            {
                *held = false;
                moved = true;
            }
        }
        if !moved {
            return open.contains(&true);
        }
    }
}

const PRELUDE: &str =
    "/// What the game calls its events, levels and rewards, so the quests can name them.
pub struct Names<'a> {
    pub events: &'a [(&'a str, quest_core::EventKey)],
    pub levels: &'a [(&'a str, quest_core::LevelKey)],
    pub rewards: &'a [(&'a str, quest_core::RewardId)],
}

pub fn find<T: Copy>(of: &[(&str, T)], name: &str) -> Option<T> {
    of.iter().find(|(known, _)| *known == name).map(|(_, found)| *found)
}

pub fn book(names: &Names<'_>) -> Option<quest_core::Book> {
    let mut book = quest_core::BookBuilder::new();
";

/// The rows of one of the tables that belong to the quest of this name, in their order.
fn of<'a>(
    held: &Option<Rows<'a>>,
    names: &[&str],
    quest: &str,
) -> Result<Vec<(&'a Structure, &'a Row)>, &'static str> {
    let mut found = Vec::new();
    if let Some(held) = held {
        for row in held.rows {
            let owner = text(
                held.structure,
                &row.value,
                "Quest",
                "Quest of a row is the name of a quest.",
            )?;
            quest_of(names, owner)?;
            if owner == quest {
                found.push((held.structure, row));
            }
        }
    }
    Ok(found)
}

/// A quest and the names of its objectives.
pub(crate) type Named<'a> = (&'a str, Vec<&'a str>);

/// The name of every objective of each quest, both in the order the book keeps them: what a
/// journal saves an objective's progress under. Nothing without both tables.
pub(crate) fn objective_names(symbols: &Symbols) -> Result<Vec<Named<'_>>, &'static str> {
    let (quests, goals) = (rows(symbols, "Quest")?, rows(symbols, "Objective")?);
    let (Some(quests), Some(_)) = (quests, &goals) else {
        return Ok(Vec::new());
    };
    let names: Vec<&str> = quests.rows.iter().map(|row| &*row.name).collect();
    let mut all = Vec::with_capacity(names.len());
    for quest in &names {
        let found = of(&goals, &names, quest)?;
        all.push((*quest, found.iter().map(|(_, row)| &*row.name).collect()));
    }
    Ok(all)
}

fn definition(
    quest: &Rows<'_>,
    at: usize,
    row: &Literal,
    names: &[&str],
    [goals, needs, fails]: [&Option<Rows<'_>>; 3],
) -> Result<String, &'static str> {
    let own = names.get(at).ok_or("A quest has no name.")?;
    let (structure, wrong) = (
        quest.structure,
        "A quest field has the wrong kind of value.",
    );
    let objectives = of(goals, names, own)?
        .into_iter()
        .map(|(structure, row)| objective(structure, &row.value))
        .collect::<Result<Vec<_>, _>>()?;
    if objectives.is_empty() {
        return Err("Every quest needs an objective.");
    }
    if objectives.len() > MAX_OBJECTIVES {
        return Err("A quest has at most 16 objectives.");
    }
    let mut required = false;
    for (structure, row) in of(goals, names, own)? {
        required |= !yes(structure, &row.value, "Optional", wrong)?;
    }
    if !required {
        return Err("Every quest needs an objective that is not optional.");
    }
    let requires = of(needs, names, own)?
        .into_iter()
        .map(|(structure, row)| asked(structure, &row.value, names, true))
        .collect::<Result<Vec<_>, _>>()?;
    let fail_when = of(fails, names, own)?
        .into_iter()
        .map(|(structure, row)| asked(structure, &row.value, names, false))
        .collect::<Result<Vec<_>, _>>()?;
    let mode = match whole(structure, row, "Mode", wrong)? {
        0 => "All",
        1 => "Sequential",
        _ => return Err("Mode of a quest is 0 (any order) or 1 (in sequence)."),
    };
    let abandon = match whole(structure, row, "Abandon", wrong)? {
        0 => "Forbidden",
        1 => "Reset",
        2 => "Keep",
        _ => return Err("Abandon of a quest is 0 (forbidden), 1 (reset) or 2 (keep)."),
    };
    let limit = seconds(float(structure, row, "TimeLimit", wrong)?)?;
    let again = seconds(float(structure, row, "RepeatAfter", wrong)?)?;
    let reward = text(structure, row, "Reward", wrong)?;
    let optional = |value: Option<String>| {
        value.map_or_else(|| "None".into(), |v| ["Some(", &v, ")"].concat())
    };
    let reward = if reward.is_empty() {
        String::from("None")
    } else {
        ["Some(find(names.rewards, ", &quoted(reward), ")?)"].concat()
    };
    Ok([
        "    book.add(quest_core::QuestDef {\n",
        "        requires: vec![",
        &requires.join(", "),
        "],\n",
        "        objectives: vec![",
        &objectives.join(", "),
        "],\n",
        "        mode: quest_core::Mode::",
        mode,
        ",\n",
        "        fail_when: vec![",
        &fail_when.join(", "),
        "],\n",
        "        time_limit: ",
        &optional(limit),
        ",\n",
        "        abandon: quest_core::Abandon::",
        abandon,
        ",\n",
        "        repeat_after: ",
        &optional(again),
        ",\n",
        "        reward: ",
        &reward,
        ",\n",
        "    }).ok()?;\n",
    ]
    .concat())
}
