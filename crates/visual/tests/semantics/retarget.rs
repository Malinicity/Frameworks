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

/// The table of the structure `kind`, with its structure and that structure.
fn table_of(fixture: &Fixture, kind: &str) -> Made<(SymbolId, SymbolId)> {
    let symbols = fixture.authoring.symbols();
    let of = symbols.structures.iter().find(|held| *held.name == *kind);
    let of = of.ok_or("no such structure")?.id;
    let mut contents = symbols.contents.iter();
    let found = contents.find(|held| held.table().is_some_and(|table| table.of == of));
    Ok((found.ok_or("no such table")?.id, of))
}

type Cells<'a> = &'a [(&'a str, Literal)];

/// Give the table of `kind` these rows, each with what its named cells say.
fn fill(fixture: &mut Fixture, kind: &str, rows: &[(&str, Cells<'_>)]) -> Outcome {
    let (id, of) = table_of(fixture, kind)?;
    let structure = fixture.authoring.symbols().structure(of);
    let structure = structure.ok_or("no structure")?;
    let mut made = Vec::new();
    for (name, cells) in rows {
        let mut fields = Vec::new();
        for (field, value) in *cells {
            let mut ports = structure.fields.iter();
            let port = ports.find(|port| *port.name == **field);
            fields.push((port.ok_or("no such field")?.id, value.clone()));
        }
        made.push(Row {
            name: (*name).into(),
            value: Literal::Record {
                of,
                fields: fields.into(),
            },
        });
    }
    let what = Box::new(Held::Table(Table { of, rows: made }));
    fixture.plan_commit(&Refactor::SetContent { id, what })?;
    Ok(())
}

/// What the cell of `field` says in the row at `at` of the table of `kind`.
fn cell(fixture: &Fixture, kind: &str, at: usize, field: &str) -> Made<String> {
    let (id, of) = table_of(fixture, kind)?;
    let symbols = fixture.authoring.symbols();
    let table = symbols.content(id).and_then(|held| held.table());
    let row = table.and_then(|table| table.rows.get(at)).ok_or("no row")?;
    let structure = symbols.structure(of).ok_or("no structure")?;
    let port = structure.fields.iter().find(|port| *port.name == *field);
    let port = port.ok_or("no such field")?.id;
    let Literal::Record { fields, .. } = &row.value else {
        return Err("not a record".into());
    };
    match fields.iter().find(|(held, _)| *held == port) {
        Some((_, Literal::Text(said))) => Ok(said.to_string()),
        _ => Err("no text in that cell".into()),
    }
}

fn said(text: &str) -> Literal {
    Literal::Text(text.into())
}

#[test]
fn a_renamed_row_is_renamed_in_the_cells_that_name_it() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateQuests)?;
    fixture.declare(&Refactor::CreateRules)?;
    fixture.declare(&Refactor::CreateItems)?;
    fixture.declare(&Refactor::CreateHost)?;
    fill(&mut fixture, "Tag", &[("fx", &[]), ("hit", &[])])?;
    fill(&mut fixture, "Event", &[("kill", &[("Tag", said("hit"))])])?;
    let abilities: Cells<'_> = &[("Cue", said("fx, hit"))];
    fill(&mut fixture, "Ability", &[("strike", abilities)])?;
    let heard: Cells<'_> = &[("Goal", Literal::Integer(0)), ("Name", said("kill"))];
    let level: Cells<'_> = &[("Goal", Literal::Integer(1)), ("Name", said("kill"))];
    fill(
        &mut fixture,
        "Objective",
        &[("heard", heard), ("level", level)],
    )?;

    fill(&mut fixture, "Tag", &[("fx", &[]), ("blow", &[])])?;
    assert_eq!(cell(&fixture, "Event", 0, "Tag")?, "blow");
    assert_eq!(cell(&fixture, "Ability", 0, "Cue")?, "fx, blow");
    // It is one step: undoing the rename brings the cells back.
    fixture.undo()?;
    assert_eq!(cell(&fixture, "Event", 0, "Tag")?, "hit");

    let renamed: Cells<'_> = &[("Tag", said("hit"))];
    fill(&mut fixture, "Event", &[("slay", renamed)])?;
    assert_eq!(cell(&fixture, "Objective", 0, "Name")?, "slay");
    // The other row follows a level, which has a table of its own.
    assert_eq!(cell(&fixture, "Objective", 1, "Name")?, "kill");

    // Rows replaced all at once are not a rename: the cells stay as written.
    fill(&mut fixture, "Tag", &[("one", &[]), ("two", &[])])?;
    assert_eq!(cell(&fixture, "Event", 0, "Tag")?, "hit");
    Ok(())
}

#[test]
fn an_event_that_happens_names_a_row_of_the_events() -> Outcome {
    let mut fixture = Fixture::new()?;
    fixture.declare(&Refactor::CreateItems)?;
    fixture.declare(&Refactor::CreateHost)?;
    fill(&mut fixture, "Event", &[("kill", &[]), ("open", &[])])?;
    let act = Act::QuestEvent(Act::FIRST_EVENT + 1);
    let reads = act.reads().ok_or("it stands for no row")?;
    let symbols = fixture.authoring.symbols();
    assert_eq!(symbols.row_name(reads, act.key()), Some("open"));
    Ok(())
}
