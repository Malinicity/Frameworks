//! The items of a game are rows of a table, written as the catalog of the inventory core.

use visual::graph::{Element, Literal, SymbolId};
use visual::semantic::{Content, Held, Port, Row, Source, Structure, Symbols, Table};

const FIELDS: [&str; 7] = [
    "Width", "Height", "Mass", "MaxStack", "Slots", "Fills", "State",
];

fn port(at: u32, name: &str) -> Port {
    let default = match name {
        "State" => Literal::List {
            of: Element::Integer,
            items: Box::new([]),
        },
        "Width" | "Height" | "MaxStack" => Literal::Integer(1),
        _ => Literal::Integer(0),
    };
    Port {
        id: SymbolId::new(at),
        name: name.into(),
        default,
    }
}

fn structure(name: &str) -> Structure {
    Structure {
        id: SymbolId::new(1),
        name: name.into(),
        version: 0,
        fields: (10..)
            .zip(FIELDS)
            .map(|(at, name)| port(at, name))
            .collect(),
        row_links: Vec::new(),
        source: Source::Here,
    }
}

/// A row that says only what differs from the defaults of the structure.
fn row(name: &str, said: &[(&str, i64)], state: &[i64]) -> Row {
    let mut fields: Vec<(SymbolId, Literal)> = said
        .iter()
        .filter_map(|(field, value)| {
            let at = (10..).zip(FIELDS).find(|(_, name)| name == field)?.0;
            Some((SymbolId::new(at), Literal::Integer(*value)))
        })
        .collect();
    if !state.is_empty() {
        fields.push((
            SymbolId::new(16),
            Literal::List {
                of: Element::Integer,
                items: state.iter().map(|value| Literal::Integer(*value)).collect(),
            },
        ));
    }
    fields.sort_by_key(|(at, _)| *at);
    Row {
        name: name.into(),
        value: Literal::Record {
            of: SymbolId::new(1),
            fields: fields.into(),
        },
    }
}

fn symbols(structure_name: &str, rows: Vec<Row>) -> Symbols {
    let mut symbols = Symbols::default();
    symbols.structures.push(structure(structure_name));
    symbols.contents.push(Content {
        id: SymbolId::new(2),
        name: "Items".into(),
        what: Held::Table(Table {
            of: SymbolId::new(1),
            rows,
            source: Source::Here,
        }),
    });
    symbols
}

fn made(symbols: &Symbols) -> Result<String, Box<dyn std::error::Error>> {
    match compiler::content(symbols) {
        Ok(Some(text)) => Ok(text),
        Ok(None) => Err("nothing was written".into()),
        Err(why) => Err(why.into()),
    }
}

#[test]
fn the_rows_of_an_item_table_become_the_catalog_numbered_by_their_order()
-> Result<(), Box<dyn std::error::Error>> {
    let text = made(&symbols(
        "Item",
        vec![
            row("herb", &[("MaxStack", 10), ("Mass", 100)], &[]),
            row(
                "sword",
                &[("Height", 3), ("Mass", 3500), ("Slots", 1), ("Fills", 1)],
                &[100],
            ),
        ],
    ))?;
    assert!(text.starts_with(compiler::WRITTEN));
    for line in [
        "pub const HERB: inventory_core::ItemProtoId = inventory_core::ItemProtoId(0);",
        "pub const SWORD: inventory_core::ItemProtoId = inventory_core::ItemProtoId(1);",
        "(\"sword\", SWORD),",
        "size: (1, 3),",
        "mass: inventory_core::Mass(3500),",
        "max_stack: 10,",
        "slots: inventory_core::SlotSet::from_bits(1),",
        "state: inventory_core::StateSchema::new(&[100])?,",
        "pub fn catalog() -> Option<inventory_core::Catalog> {",
    ] {
        assert!(text.contains(line), "missing: {line}");
    }
    Ok(())
}

#[test]
fn a_table_of_any_other_structure_writes_nothing() {
    let other = symbols("Loot", vec![row("herb", &[], &[])]);
    assert_eq!(compiler::content(&other), Ok(None));
}

#[test]
fn an_item_that_the_inventory_could_not_hold_is_refused_by_name() {
    for (said, field) in [
        (("Width", 0), "Width"),
        (("Height", 300), "Height"),
        (("MaxStack", 0), "MaxStack"),
        (("Slots", -1), "Slots"),
        (("Mass", -5), "Mass"),
        (("Fills", 3), "Fills"),
    ] {
        let refused = compiler::content(&symbols("Item", vec![row("x", &[said], &[])]));
        assert!(
            matches!(refused, Err(why) if why.contains(field)),
            "{field}: {refused:?}"
        );
    }
}
