//! The text cells of a game's tables that name a row of another table. A row that is
//! renamed goes on being named by them.

use crate::graph::Literal;
use crate::semantic::{Content, Held, Structure, Symbols, Table};

/// How a cell names rows.
#[derive(Clone, Copy)]
enum Names {
    /// One row of the table of this structure.
    One(&'static str),
    /// Rows of it, separated by commas.
    Several(&'static str),
    /// One row of the table that a whole number cell of the same row chooses.
    Chosen(&'static str, &'static [(i64, &'static str)]),
}

/// The structure, the field and what its text names, as the compiler reads them.
const CELLS: [(&str, &str, Names); 29] = [
    ("Quest", "Reward", Names::One("Reward")),
    ("Objective", "Quest", Names::One("Quest")),
    (
        "Objective",
        "Name",
        Names::Chosen("Goal", &[(0, "Event"), (1, "Level"), (2, "Level")]),
    ),
    ("Requirement", "Quest", Names::One("Quest")),
    (
        "Requirement",
        "Name",
        Names::Chosen("Kind", &[(0, "Quest"), (1, "Level")]),
    ),
    ("Failure", "Quest", Names::One("Quest")),
    (
        "Failure",
        "Name",
        Names::Chosen("Kind", &[(0, "Event"), (1, "Level")]),
    ),
    ("Kit", "Item", Names::One("Item")),
    ("Kit", "Requires", Names::One("Tag")),
    ("Kit", "Tag", Names::One("Tag")),
    ("Kit", "Ability", Names::One("Ability")),
    ("Kit", "Effect", Names::One("Effect")),
    ("Kit", "Consume", Names::One("Effect")),
    ("Reward", "Take", Names::One("Item")),
    ("Reward", "Give", Names::One("Item")),
    ("Reward", "Effect", Names::One("Effect")),
    ("Reward", "Ability", Names::One("Ability")),
    ("Reward", "Event", Names::One("Tag")),
    ("Event", "Tag", Names::One("Tag")),
    (
        "Level",
        "Name",
        Names::Chosen("Source", &[(1, "Item"), (2, "Attribute"), (3, "Tag")]),
    ),
    ("Ability", "Effect", Names::One("Effect")),
    ("Ability", "Cost", Names::One("Attribute")),
    ("Ability", "CooldownTag", Names::One("Tag")),
    ("Ability", "Cue", Names::Several("Tag")),
    ("Effect", "Grants", Names::One("Tag")),
    ("Change", "Effect", Names::One("Effect")),
    ("Change", "Attribute", Names::One("Attribute")),
    ("Change", "SourceAttribute", Names::One("Attribute")),
    ("Attribute", "MaxAttribute", Names::One("Attribute")),
];

/// The old and new name, when one row and no other was renamed where it stands.
/// Rows replaced together cannot be told apart from other rows.
fn renamed<'a>(before: &'a Table, after: &'a Table) -> Option<(&'a str, &'a str)> {
    if before.rows.len() != after.rows.len() {
        return None;
    }
    let mut pairs = before.rows.iter().zip(&after.rows);
    let mut changed = pairs.by_ref().filter(|(was, now)| was.name != now.name);
    let (was, now) = changed.next()?;
    let kept = |table: &Table, name: &str| table.rows.iter().any(|row| *row.name == *name);
    let alone = changed.next().is_none() && !kept(after, &was.name) && !kept(before, &now.name);
    alone.then_some((&*was.name, &*now.name))
}

/// What the row says in `field`: its own value, or else the one the structure declares.
fn said<'a>(
    structure: &'a Structure,
    fields: &'a [(crate::graph::SymbolId, Literal)],
    field: &str,
) -> Option<&'a Literal> {
    let port = structure.fields.iter().find(|port| *port.name == *field)?;
    let own = fields.iter().find(|(id, _)| *id == port.id);
    Some(own.map_or(&port.default, |(_, value)| value))
}

/// What a cell says once the row `old` of `kind` is called `new`; none if it named no
/// such row.
fn following(names: Names, text: &str, kind: &str, (old, new): (&str, &str)) -> Option<String> {
    match names {
        Names::One(of) => (of == kind && text == old).then(|| new.into()),
        Names::Several(of) => {
            if of != kind || !text.split(',').any(|part| part.trim() == old) {
                return None;
            }
            let parts = text.split(',').map(|part| {
                if part.trim() == old {
                    part.replacen(old, new, 1)
                } else {
                    part.into()
                }
            });
            Some(parts.collect::<Vec<String>>().join(","))
        }
        // Resolved to one table before it gets here.
        Names::Chosen(..) => None,
    }
}

fn follow_row(structure: &Structure, value: &mut Literal, kind: &str, change: (&str, &str)) {
    let Literal::Record { fields, .. } = value else {
        return;
    };
    for (_, field, names) in CELLS.iter().filter(|held| *structure.name == *held.0) {
        let names = match *names {
            Names::Chosen(by, tables) => {
                let Some(Literal::Integer(chosen)) = said(structure, fields, by) else {
                    continue;
                };
                let Some((_, of)) = tables.iter().find(|(value, _)| value == chosen) else {
                    continue;
                };
                Names::One(of)
            }
            other => other,
        };
        let Some(port) = structure.fields.iter().find(|port| *port.name == **field) else {
            continue;
        };
        for (id, held) in fields.iter_mut() {
            if *id == port.id
                && let Literal::Text(text) = held
                && let Some(now) = following(names, text, kind, change)
            {
                *held = Literal::Text(now.into());
            }
        }
    }
}

/// Rename, in every table, the cells that name the one row of the table of `kind` that
/// got another name between `before` and `after`.
pub(super) fn follow_cells(
    symbols: &Symbols,
    kind: &str,
    (before, after): (&Table, &Table),
    contents: &mut [Content],
) {
    let Some(change) = renamed(before, after) else {
        return;
    };
    for content in contents {
        let Held::Table(table) = &mut content.what else {
            continue;
        };
        let Some(structure) = symbols.structure(table.of) else {
            continue;
        };
        for row in &mut table.rows {
            follow_row(structure, &mut row.value, kind, change);
        }
    }
}
