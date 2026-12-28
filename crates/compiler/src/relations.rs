//! Refusing what the cells of the tables name and nothing declares. Which column names
//! what is said once, by `visual::semantic::relations`, and walked here.

use crate::rows::{has, table, text};
use visual::semantic::relations::{Link, Names, RELATIONS, Target, named_cells, relation};
use visual::semantic::{Row, Structure, Symbols};

const SEVERAL: &str = "A document holds one table of each kind of row.";

/// Refuse the first name that a row of `rows` gives and no row of its table has, among
/// the links `which` asks about. Returns what a game lacks when code is left to
/// declare the rows of a table that is absent.
pub(crate) fn admit(
    symbols: &Symbols,
    structure: &Structure,
    rows: &[Row],
    which: impl Fn(&Link) -> bool,
) -> Result<Option<&'static str>, &'static str> {
    let mut by_hand = None;
    for row in rows {
        for (link, name) in named_cells(structure, &row.value) {
            if !which(&link) {
                continue;
            }
            if name.is_empty() {
                if link.needed {
                    return Err(link.lacks);
                }
                continue;
            }
            // A class, a function and a dialogue are found by who builds them.
            let Target::Row(of) = link.to else {
                continue;
            };
            match table(symbols, of, SEVERAL)? {
                Some((_, held)) if held.rows.iter().any(|row| *row.name == *name) => {}
                None if link.by_hand => by_hand = by_hand.or(Some(link.lacks)),
                _ => return Err(link.lacks),
            }
        }
    }
    Ok(by_hand)
}

/// What a build says of the column `field` of the table of `of` naming nothing; of a
/// column another cell chooses for, what its first choice says.
pub(crate) fn lacks(of: &str, field: &str) -> &'static str {
    let link = relation(of, field).and_then(|held| match held.names {
        Names::One(link) | Names::Several(link) => Some(link),
        Names::Chosen(_, choices) => choices.first().map(|(_, link)| *link),
    });
    link.map_or("A row names something that is not there.", |link| {
        link.lacks
    })
}

/// What the cells of the columns that name one of `wanted` say, empty ones left out.
/// `several` and `wrong` are what a second table and a cell that is no text refuse.
pub(crate) fn named<'a>(
    symbols: &'a Symbols,
    wanted: impl Fn(Target) -> bool,
    (several, wrong): (&'static str, &'static str),
) -> Result<Vec<(Target, &'a str)>, &'static str> {
    let mut found = Vec::new();
    for held in &RELATIONS {
        let Names::One(link) = held.names else {
            continue;
        };
        if !wanted(link.to) {
            continue;
        }
        let Some((structure, content)) = table(symbols, held.of, several)? else {
            continue;
        };
        if !has(structure, held.field) {
            continue;
        }
        for row in &content.rows {
            let name = text(structure, &row.value, held.field, wrong)?;
            if !name.is_empty() {
                found.push((link.to, name));
            }
        }
    }
    Ok(found)
}
