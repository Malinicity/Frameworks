//! The quests of a game are rows of four tables, written as the book of the quest core.

mod tables;

use tables::{Said, add as table, seconds, text};
use visual::graph::{Literal, SymbolId};
use visual::semantic::{Held, Row, Symbols};

fn defaults(structure: &str) -> Vec<(&'static str, Literal)> {
    match structure {
        "Quest" => vec![
            ("Mode", Literal::Integer(0)),
            ("Abandon", Literal::Integer(1)),
            ("TimeLimit", seconds(0.0)),
            ("RepeatAfter", seconds(0.0)),
            ("Reward", text("")),
        ],
        "Objective" => vec![
            ("Quest", text("")),
            ("Goal", Literal::Integer(0)),
            ("Name", text("")),
            ("Target", Literal::Integer(1)),
            ("Optional", Literal::Boolean(false)),
            ("Hidden", Literal::Boolean(false)),
        ],
        _ => vec![
            ("Quest", text("")),
            ("Kind", Literal::Integer(0)),
            ("Name", text("")),
            ("AtLeast", Literal::Integer(1)),
        ],
    }
}

fn add(symbols: &mut Symbols, at: u32, name: &str, rows: &[(&str, Said)]) {
    table(symbols, at, name, &defaults(name), rows);
}

fn sample() -> Symbols {
    let mut symbols = Symbols::default();
    add(
        &mut symbols,
        1,
        "Quest",
        &[
            ("gather", vec![("Reward", text("herbs_paid"))]),
            ("hunt", vec![("Mode", Literal::Integer(1))]),
            (
                "patrol",
                vec![
                    ("Abandon", Literal::Integer(0)),
                    ("TimeLimit", seconds(0.4)),
                ],
            ),
        ],
    );
    add(
        &mut symbols,
        2,
        "Objective",
        &[
            (
                "a",
                vec![
                    ("Quest", text("gather")),
                    ("Goal", Literal::Integer(1)),
                    ("Name", text("herbs")),
                    ("Target", Literal::Integer(3)),
                ],
            ),
            (
                "b",
                vec![
                    ("Quest", text("hunt")),
                    ("Name", text("kill_wolf")),
                    ("Target", Literal::Integer(2)),
                ],
            ),
            (
                "c",
                vec![
                    ("Quest", text("hunt")),
                    ("Name", text("scout")),
                    ("Optional", Literal::Boolean(true)),
                ],
            ),
            (
                "d",
                vec![("Quest", text("patrol")), ("Name", text("patrol"))],
            ),
        ],
    );
    add(
        &mut symbols,
        3,
        "Requirement",
        &[(
            "r",
            vec![("Quest", text("patrol")), ("Name", text("gather"))],
        )],
    );
    add(
        &mut symbols,
        4,
        "Failure",
        &[("f", vec![("Quest", text("hunt")), ("Name", text("flee"))])],
    );
    symbols
}

fn written(symbols: &Symbols) -> Result<String, Box<dyn std::error::Error>> {
    match compiler::content(symbols) {
        Ok(Some(source)) => Ok(source),
        _ => Err("the quests were not written".into()),
    }
}

#[test]
fn the_rows_of_the_quest_tables_become_the_book_numbered_by_their_order()
-> Result<(), Box<dyn std::error::Error>> {
    let source = written(&sample())?;
    assert!(source.starts_with(compiler::WRITTEN), "{source}");
    for line in [
        "pub const GATHER: quest_core::QuestId = quest_core::QuestId(0);",
        "pub const PATROL: quest_core::QuestId = quest_core::QuestId(2);",
        "(\"hunt\", HUNT),",
        "pub fn book(names: &Names<'_>) -> Option<quest_core::Book> {",
        "mode: quest_core::Mode::Sequential,",
        "abandon: quest_core::Abandon::Forbidden,",
        "time_limit: Some(0.4),",
        "reward: Some(find(names.rewards, \"herbs_paid\")?),",
        "key: find(names.levels, \"herbs\")?",
        "target: 3,",
        "optional: true,",
        "quest_core::Condition::Quest(GATHER)",
        "quest_core::Failure::Event(find(names.events, \"flee\")?)",
    ] {
        assert!(source.contains(line), "{line}\n{source}");
    }
    Ok(())
}

#[test]
fn a_quest_that_the_book_could_not_hold_is_refused_by_name() {
    let mut bad = sample();
    if let Some(Held::Table(table)) = bad.contents.get_mut(1).map(|held| &mut held.what) {
        table.rows.push(Row {
            name: "lost".into(),
            value: Literal::Record {
                of: SymbolId::new(2),
                fields: vec![(SymbolId::new(201), text("nowhere"))].into(),
            },
        });
    }
    assert!(matches!(
        compiler::content(&bad),
        Err(why) if why.contains("quest")
    ));
}

/// Says `value` in the field of one row of the table at `table` of the sample.
fn say(symbols: &mut Symbols, table: usize, row: usize, field: u32, value: Literal) {
    if let Some(Held::Table(held)) = symbols.contents.get_mut(table).map(|held| &mut held.what)
        && let Some(row) = held.rows.get_mut(row)
        && let Literal::Record { fields, .. } = &mut row.value
    {
        let id = SymbolId::new(field);
        let mut said = fields.to_vec();
        said.retain(|(at, _)| *at != id);
        said.push((id, value));
        said.sort_by_key(|(at, _)| *at);
        *fields = said.into();
    }
}

/// The sample with `count` more objectives for its first quest, which has one.
fn crowded(count: usize) -> Symbols {
    let mut symbols = sample();
    if let Some(Held::Table(table)) = symbols.contents.get_mut(1).map(|held| &mut held.what)
        && let Some(first) = table.rows.first().cloned()
    {
        table.rows.extend(std::iter::repeat_n(first, count));
    }
    symbols
}

#[test]
fn a_quest_with_more_objectives_than_the_log_counts_is_refused() {
    assert!(compiler::content(&crowded(15)).is_ok());
    assert_eq!(
        compiler::content(&crowded(16)),
        Err("A quest has at most 16 objectives.")
    );
}

#[test]
fn a_quest_with_no_required_objective_is_refused() {
    let mut bad = sample();
    say(&mut bad, 1, 0, 205, Literal::Boolean(true));
    assert_eq!(
        compiler::content(&bad),
        Err("Every quest needs an objective that is not optional.")
    );
}

#[test]
fn an_objective_with_a_target_below_one_is_refused() {
    for target in [0, -1] {
        let mut bad = sample();
        say(&mut bad, 1, 0, 204, Literal::Integer(target));
        assert_eq!(
            compiler::content(&bad),
            Err("Target of an objective is a whole number from 1."),
            "{target}"
        );
    }
}

#[test]
fn quests_that_require_each_other_are_refused() {
    let circle = Err("The requirements of quests cannot go in a circle.");
    // `patrol` requires `gather`, which here requires `patrol` in turn.
    let mut bad = sample();
    if let Some(Held::Table(table)) = bad.contents.get_mut(2).map(|held| &mut held.what)
        && let Some(first) = table.rows.first().cloned()
    {
        table.rows.push(first);
    }
    say(&mut bad, 2, 1, 301, text("gather"));
    say(&mut bad, 2, 1, 303, text("patrol"));
    assert_eq!(compiler::content(&bad), circle);
    let mut own = sample();
    say(&mut own, 2, 0, 303, text("patrol"));
    assert_eq!(compiler::content(&own), circle);
}
