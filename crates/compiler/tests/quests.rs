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
