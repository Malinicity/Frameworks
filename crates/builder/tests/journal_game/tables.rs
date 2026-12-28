//! The tables both journal games share: stacking items in bags of four cells,
//! and quests asked by a level that follows the herbs.

use super::rows::{Said, add, seconds, text};
use visual::graph::{Element, Literal};
use visual::semantic::Symbols;

pub fn whole(value: i64) -> Literal {
    Literal::Integer(value)
}

/// The items and the rules every bag of the game follows.
pub fn items(symbols: &mut Symbols) {
    let state = Literal::List {
        of: Element::Integer,
        items: Box::new([]),
    };
    let stacked: Said = vec![("MaxStack", whole(10))];
    add(
        symbols,
        90_000,
        "Item",
        &[
            ("Width", whole(1)),
            ("Height", whole(1)),
            ("Mass", whole(1)),
            ("MaxStack", whole(1)),
            ("Slots", whole(0)),
            ("Fills", whole(0)),
            ("State", state),
        ],
        &[("herb", stacked), ("gem", vec![]), ("relic", vec![])],
    );
    add(
        symbols,
        90_100,
        "Bag",
        &[
            ("Width", whole(4)),
            ("Height", whole(1)),
            ("MayTurn", Literal::Boolean(false)),
            ("Capacity", whole(0)),
            ("MaxItems", whole(8)),
        ],
        &[("bag", vec![])],
    );
}

/// The defaults of a quest row.
pub fn quest_columns() -> Vec<(&'static str, Literal)> {
    vec![
        ("Mode", whole(0)),
        ("Abandon", whole(1)),
        ("TimeLimit", seconds(0.0)),
        ("RepeatAfter", seconds(0.0)),
        ("Reward", text("")),
    ]
}

/// The defaults of an objective row.
pub fn objective_columns() -> Vec<(&'static str, Literal)> {
    let no = Literal::Boolean(false);
    vec![
        ("Quest", text("")),
        ("Goal", whole(0)),
        ("Name", text("")),
        ("Target", whole(1)),
        ("Optional", no.clone()),
        ("Hidden", no),
    ]
}

/// The level `herbs`, which counts the herbs held.
pub fn herbs(symbols: &mut Symbols) {
    add(
        symbols,
        90_400,
        "Level",
        &[("Source", whole(0)), ("Name", text(""))],
        &[("herbs", vec![("Source", whole(1)), ("Name", text("herb"))])],
    );
}
