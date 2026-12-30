//! Numbers of a query and of a tree read from a row of a table of the game.

use super::{Outcome, chest, surround, symbols_with, written};
use visual::graph::{Float, Literal, SymbolId};
use visual::semantic::{
    Amount, CellRef, Content, GameTask, Held, Port, QueryField, Row, Source, Structure, Symbols,
    Table, TreeTask,
};

/// `symbols` with the table `Ranges`, whose row `Melee` says the radius 7.5.
fn ranged(mut symbols: Symbols) -> Result<Symbols, &'static str> {
    let radius = Float::new(7.5).ok_or("radius")?;
    symbols.structures.push(Structure {
        id: SymbolId::new(40),
        name: "Range".into(),
        version: 1,
        fields: vec![Port {
            id: SymbolId::new(41),
            name: "radius".into(),
            default: Literal::Float(radius),
        }],
        source: Source::Here,
    });
    symbols.contents.push(Content {
        id: SymbolId::new(42),
        name: "Ranges".into(),
        what: Held::Table(Table {
            of: SymbolId::new(40),
            rows: vec![Row {
                name: "Melee".into(),
                value: Literal::Boolean(false),
            }],
            source: Source::Here,
        }),
    });
    Ok(symbols)
}

#[test]
fn a_number_of_a_query_is_read_from_a_row_of_a_table() -> Outcome {
    let mut query = surround()?;
    query
        .set(QueryField::Number(0), "@Ranges.Melee.radius")
        .map_err(|_| "a query does not take a cell")?;
    let symbols = ranged(symbols_with(vec![], vec![("Surround", query.clone())]))?;
    let out = written(&symbols)?;
    assert!(out.contains("radius: 7.5_f64"), "{out}");
    let bare = symbols_with(vec![], vec![("Surround", query)]);
    assert!(
        written(&bare).is_err(),
        "a table that is not there is not read"
    );
    Ok(())
}

#[test]
fn a_game_task_tells_the_game_its_values() -> Outcome {
    let cell = CellRef::of("@Ranges.Melee.radius").ok_or("no cell")?;
    let three = Float::new(3.0).ok_or("three")?;
    let swing = |values| {
        let name = "Swing".into();
        TreeTask::Game(GameTask { name, values })
    };
    let mut tree = chest();
    let state = tree.states.last_mut().ok_or("no state")?;
    let told = vec![Amount::Fixed(three), Amount::Cell(cell)];
    state.tasks.push(swing(told.clone()));
    let symbols = ranged(symbols_with(vec![("Chest", tree.clone())], vec![]))?;
    let out = written(&symbols)?;
    let method = "fn task_numbers(&self, state: StateId, task: u8) -> &'static [f64]";
    assert!(out.contains(method), "{out}");
    assert!(out.contains("(2, 2) => &[3_f64, 7.5_f64],"), "{out}");
    // Both are waiting at once and one answer is for both: which values?
    let root = tree.states.first_mut().ok_or("no state")?;
    root.tasks.push(swing(vec![Amount::Fixed(three)]));
    let symbols = ranged(symbols_with(vec![("Chest", tree.clone())], vec![]))?;
    assert!(written(&symbols).is_err(), "one name, two sets of values");
    let root = tree.states.first_mut().ok_or("no state")?;
    root.tasks = vec![swing(told)];
    let symbols = ranged(symbols_with(vec![("Chest", tree)], vec![]))?;
    assert!(written(&symbols).is_ok(), "the same values say one thing");
    Ok(())
}

#[test]
fn a_wait_of_a_tree_is_read_from_a_row_of_a_table() -> Outcome {
    let mut tree = chest();
    let state = tree.states.last_mut().ok_or("no state")?;
    let cell = CellRef::of("@Ranges.Melee.radius").ok_or("no cell")?;
    state.tasks.push(TreeTask::WaitFor(cell));
    let symbols = ranged(symbols_with(vec![("Chest", tree)], vec![]))?;
    let out = written(&symbols)?;
    assert!(out.contains("7.5"), "{out}");
    Ok(())
}
