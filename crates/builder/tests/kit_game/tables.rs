//! The tables both games share: items in a bag, attributes and effects.

use super::rows::{Said, add, seconds, text};
use visual::graph::{Element, Literal};
use visual::semantic::Symbols;

pub fn whole(value: i64) -> Literal {
    Literal::Integer(value)
}

pub fn numbers(of: &[i64]) -> Literal {
    Literal::List {
        of: Element::Integer,
        items: of.iter().copied().map(Literal::Integer).collect(),
    }
}

/// The items, the bag they go in, a hand to hold one and these kits, of `columns`.
pub fn items(
    symbols: &mut Symbols,
    items: &[(&str, Said)],
    columns: &[&str],
    kits: &[(&str, Said)],
) {
    add(
        symbols,
        90_000,
        "Item",
        &[
            ("Width", whole(1)),
            ("Height", whole(1)),
            ("Mass", whole(1)),
            ("MaxStack", whole(5)),
            ("Slots", whole(0)),
            ("Fills", whole(0)),
            ("State", numbers(&[])),
        ],
        items,
    );
    add(
        symbols,
        90_100,
        "Bag",
        &[
            ("Width", whole(4)),
            ("Height", whole(2)),
            ("MayTurn", Literal::Boolean(false)),
            ("Capacity", whole(0)),
            ("MaxItems", whole(8)),
        ],
        &[("bag", vec![])],
    );
    add(
        symbols,
        90_200,
        "Slot",
        &[("Note", text(""))],
        &[("hand", vec![])],
    );
    let defaults: Vec<(&str, Literal)> = columns.iter().map(|name| (*name, text(""))).collect();
    add(symbols, 90_300, "Kit", &defaults, kits);
}

/// The attributes of the game, each with its base value.
pub fn attributes(symbols: &mut Symbols, held: &[(&str, f64)]) {
    let rows: Vec<(&str, Said)> = held
        .iter()
        .map(|(name, base)| (*name, vec![("Base", seconds(*base))]))
        .collect();
    add(
        symbols,
        90_400,
        "Attribute",
        &[
            ("Base", seconds(0.0)),
            ("Meta", Literal::Boolean(false)),
            ("Clamp", Literal::Boolean(false)),
            ("Min", seconds(0.0)),
            ("Max", seconds(0.0)),
            ("MaxAttribute", text("")),
        ],
        &rows,
    );
}

/// Effects of the policy each row says: instant unless it says otherwise.
pub fn effects(symbols: &mut Symbols, held: &[(&str, Said)]) {
    add(
        symbols,
        90_500,
        "Effect",
        &[
            ("Policy", whole(0)),
            ("Duration", seconds(0.0)),
            ("Turns", whole(0)),
            ("Period", seconds(0.0)),
            ("Grants", text("")),
        ],
        held,
    );
}
