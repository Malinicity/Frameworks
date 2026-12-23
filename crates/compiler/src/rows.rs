//! Reading the rows of the tables the compiler turns into the content of the
//! cores: a row says only what differs from the defaults of its structure.

use visual::graph::Literal;
use visual::semantic::{Held, Row, Structure, Symbols, Table};

/// The one table of the structure with this name, or none. Two are refused.
pub(crate) fn table<'a>(
    symbols: &'a Symbols,
    structure: &str,
    several: &'static str,
) -> Result<Option<(&'a Structure, &'a Table)>, &'static str> {
    let mut found = symbols
        .contents
        .iter()
        .filter_map(|held| match &held.what {
            Held::Table(table) => Some(table),
            _ => None,
        })
        .filter_map(|table| {
            let held = symbols.structures.iter().find(|s| s.id == table.of)?;
            (*held.name == *structure).then_some((held, table))
        });
    let first = found.next();
    if found.next().is_some() {
        return Err(several);
    }
    Ok(first)
}

/// What a row says of one field: its own value, or the default of the structure.
pub(crate) fn said<'a>(
    structure: &'a Structure,
    row: &'a Literal,
    field: &str,
) -> Result<&'a Literal, &'static str> {
    let Some(port) = structure.fields.iter().find(|port| *port.name == *field) else {
        return Err("A structure the compiler reads lacks one of its fields.");
    };
    if let Literal::Record { fields, .. } = row
        && let Some((_, value)) = fields.iter().find(|(at, _)| *at == port.id)
    {
        return Ok(value);
    }
    Ok(&port.default)
}

pub(crate) fn whole(
    structure: &Structure,
    row: &Literal,
    field: &str,
    wrong: &'static str,
) -> Result<i64, &'static str> {
    match said(structure, row, field)? {
        Literal::Integer(value) => Ok(*value),
        _ => Err(wrong),
    }
}

pub(crate) fn text<'a>(
    structure: &'a Structure,
    row: &'a Literal,
    field: &str,
    wrong: &'static str,
) -> Result<&'a str, &'static str> {
    match said(structure, row, field)? {
        Literal::Text(value) => Ok(value),
        _ => Err(wrong),
    }
}

pub(crate) fn yes(
    structure: &Structure,
    row: &Literal,
    field: &str,
    wrong: &'static str,
) -> Result<bool, &'static str> {
    match said(structure, row, field)? {
        Literal::Boolean(value) => Ok(*value),
        _ => Err(wrong),
    }
}

pub(crate) fn float(
    structure: &Structure,
    row: &Literal,
    field: &str,
    wrong: &'static str,
) -> Result<f64, &'static str> {
    match said(structure, row, field)? {
        Literal::Float(value) => Ok(value.get()),
        _ => Err(wrong),
    }
}

/// The name of the content that holds this table.
pub(crate) fn named<'a>(symbols: &'a Symbols, held: &Table) -> Option<&'a str> {
    symbols
        .contents
        .iter()
        .find_map(|content| match &content.what {
            Held::Table(table) if std::ptr::eq(table, held) => Some(&*content.name),
            _ => None,
        })
}

/// A number as Rust writes a float, so `1` is `1.0`.
pub(crate) fn decimal(value: f64) -> String {
    let mut shown = value.to_string();
    if !shown.contains(['.', 'e', 'E']) {
        shown.push_str(".0");
    }
    shown
}

/// The rows of one kind of table, with the structure that says their fields.
pub(crate) struct Rows<'a> {
    pub structure: &'a Structure,
    pub rows: &'a [Row],
}

/// The rows of the table of the structure `name`, or none when there is no such table.
pub(crate) fn rows<'a>(
    symbols: &'a Symbols,
    name: &str,
    several: &'static str,
) -> Result<Option<Rows<'a>>, &'static str> {
    Ok(
        table(symbols, name, several)?.map(|(structure, held)| Rows {
            structure,
            rows: &held.rows,
        }),
    )
}

/// Whether the structure has this column: a table made before a column existed
/// lacks it, and says nothing with it.
pub(crate) fn has(structure: &Structure, field: &str) -> bool {
    structure.fields.iter().any(|port| *port.name == *field)
}
