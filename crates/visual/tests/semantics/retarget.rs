//! A dialogue and a state tree name a row of a table by where it stands. Putting a row
//! in, moving one or taking one out leaves them naming the row they named.

use super::support::{Fixture, Made, Outcome};
use visual::authoring::Refactor;
use visual::graph::{Literal, SymbolId};
use visual::semantic::{Act, Beat, Check, Dialogue, Held, Row, StateTree, Table, Then, TreeTask};

fn rows(of: SymbolId, names: &[&str]) -> Box<Held> {
    let row = |name: &&str| Row {
        name: (*name).into(),
        value: Literal::Record {
            of,
            fields: Box::default(),
        },
    };
    let rows = names.iter().map(row).collect();
    Box::new(Held::Table(Table { of, rows }))
}

struct Game {
    fixture: Fixture,
    tag: SymbolId,
    table: SymbolId,
    dialogue: SymbolId,
    tree: SymbolId,
}

/// A table of the tags `a` and `b`; a dialogue that asks for `b` and tags `a`, and a
/// state tree that tags `b`.
fn game() -> Made<Game> {
    let mut fixture = Fixture::new()?;
    let tag = fixture.declare(&Refactor::CreateStructure)?;
    let name = "Tag".into();
    fixture.plan_commit(&Refactor::Rename { id: tag, name })?;
    let table = fixture.declare(&Refactor::CreateTable(tag))?;
    let what = rows(tag, &["a", "b"]);
    fixture.plan_commit(&Refactor::SetContent { id: table, what })?;

    let dialogue = fixture.declare(&Refactor::CreateDialogue)?;
    let beats = vec![
        Beat::Branch {
            check: Check::Tag { key: 1 },
            then: Then::Beat(1),
            otherwise: Then::End,
        },
        Beat::Do {
            act: Act::AddTag(0),
            then: Then::End,
        },
    ];
    let what = Box::new(Held::Dialogue(Dialogue { beats }));
    fixture.plan_commit(&Refactor::SetContent { id: dialogue, what })?;

    let tree = fixture.declare(&Refactor::CreateStateTree)?;
    let mut held = StateTree::new();
    let root = held.states.first_mut().ok_or("no root state")?;
    root.tasks.push(TreeTask::Do(Act::AddTag(1)));
    let what = Box::new(Held::StateTree(held));
    fixture.plan_commit(&Refactor::SetContent { id: tree, what })?;
    Ok(Game {
        fixture,
        tag,
        table,
        dialogue,
        tree,
    })
}

impl Game {
    fn set(&mut self, names: &[&str]) -> Outcome {
        let (id, what) = (self.table, rows(self.tag, names));
        self.fixture
            .plan_commit(&Refactor::SetContent { id, what })?;
        Ok(())
    }

    /// The names of the rows that the dialogue asks for and tags, and that the tree tags.
    fn named(&self) -> Made<[String; 3]> {
        let symbols = self.fixture.authoring.symbols();
        let held = symbols
            .content(self.dialogue)
            .and_then(|held| held.dialogue());
        let beats = &held.ok_or("no dialogue")?.beats;
        let [Beat::Branch { check, .. }, Beat::Do { act, .. }] = beats.as_slice() else {
            return Err("two beats".into());
        };
        let held = symbols
            .content(self.tree)
            .and_then(|held| held.state_tree());
        let root = held.and_then(|held| held.states.first());
        let Some(TreeTask::Do(task)) = root.and_then(|root| root.tasks.first()) else {
            return Err("no task".into());
        };
        let name = |key| {
            let found = symbols.row_name(("Tag", 0), key);
            found.map(String::from).ok_or("a number names no row")
        };
        Ok([name(check.pair().0)?, name(act.key())?, name(task.key())?])
    }
}

#[test]
fn what_names_a_row_goes_on_naming_it_as_rows_are_put_in_moved_and_taken_out() -> Outcome {
    let mut game = game()?;
    assert_eq!(game.named()?, ["b", "a", "b"]);
    for names in [&["first", "a", "b"][..], &["first", "b", "a"], &["b", "a"]] {
        game.set(names)?;
        assert_eq!(game.named()?, ["b", "a", "b"], "{names:?}");
    }
    // Undoing a change of the table undoes what followed it, in the same step.
    game.fixture.undo()?;
    assert_eq!(game.named()?, ["b", "a", "b"]);
    game.set(&["b", "a"])?;
    // A row renamed where it stands is the same row.
    game.set(&["c", "a"])?;
    assert_eq!(game.named()?, ["c", "a", "c"]);
    Ok(())
}

#[test]
fn a_row_that_is_named_is_not_taken_out() -> Outcome {
    let mut game = game()?;
    assert!(game.set(&["b"]).is_err(), "the dialogue tags `a`");
    assert_eq!(game.named()?, ["b", "a", "b"]);
    Ok(())
}
