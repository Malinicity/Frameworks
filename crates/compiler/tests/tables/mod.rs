//! Tables of rows built by hand, for the tests of what the compiler writes from them.

use visual::graph::{Float, Literal, SymbolId};
use visual::semantic::{Content, Held, Port, Row, Source, Structure, Symbols, Table};

pub type Said<'a> = Vec<(&'a str, Literal)>;

pub fn text(value: &str) -> Literal {
    Literal::Text(value.into())
}

pub fn seconds(value: f64) -> Literal {
    Float::new(value).map_or(Literal::Integer(0), Literal::Float)
}

/// A structure of `defaults` and a table of it with `rows`, each saying only
/// what differs from the defaults. Ids are `at * 100 + n` for the fields.
pub fn add(
    symbols: &mut Symbols,
    at: u32,
    name: &str,
    defaults: &[(&str, Literal)],
    rows: &[(&str, Said)],
) {
    let base = at * 100;
    symbols.structures.push(Structure {
        id: SymbolId::new(at),
        name: name.into(),
        version: 0,
        fields: (base + 1..)
            .zip(defaults)
            .map(|(id, (field, default))| Port {
                id: SymbolId::new(id),
                name: (*field).into(),
                default: default.clone(),
            })
            .collect(),
        row_links: Vec::new(),
        source: Source::Here,
    });
    let rows = rows
        .iter()
        .map(|(row, said)| {
            let mut fields: Vec<(SymbolId, Literal)> = said
                .iter()
                .filter_map(|(field, value)| {
                    let at = (base + 1..).zip(defaults).find(|(_, (f, _))| f == field)?;
                    Some((SymbolId::new(at.0), value.clone()))
                })
                .collect();
            fields.sort_by_key(|(id, _)| *id);
            Row {
                name: (*row).into(),
                value: Literal::Record {
                    of: SymbolId::new(at),
                    fields: fields.into(),
                },
            }
        })
        .collect();
    symbols.contents.push(Content {
        id: SymbolId::new(at + 50),
        name: name.into(),
        what: Held::Table(Table {
            of: SymbolId::new(at),
            rows,
            source: Source::Here,
        }),
    });
}
