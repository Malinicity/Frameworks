//! A query and a state tree read numbers as `@Table.Row.column`. A renamed row,
//! table or column is followed by them, and one they read is not taken out.

use super::support::{Fixture, Made, Outcome, field, port};
use visual::authoring::uses::{Names, Renamed, left_behind};
use visual::authoring::{Refactor, Renaming};
use visual::document::encode;
use visual::graph::{Literal, SymbolId};
use visual::semantic::relations::{Calculations, CellPart, Subject};
use visual::semantic::{
    Amount, CellRef, Compare, ContentError, GameTask, Held, Query, QueryField, Row, RulePriority,
    StateTree, Table, TreeCompare, TreeRule, TreeTask, TreeValue, TreeVariable, TreeWhen,
};

/// The table `Ranges` of the structure `Range`, with the rows `Melee` and `Far`.
struct Ranges {
    of: SymbolId,
    table: SymbolId,
    radius: SymbolId,
    pause: SymbolId,
}

fn rows(of: SymbolId, names: &[&str]) -> Box<Held> {
    let row = |name: &&str| Row {
        name: (*name).into(),
        value: Literal::Record {
            of,
            fields: Vec::new().into(),
        },
    };
    Box::new(Held::Table(Table {
        of,
        rows: names.iter().map(row).collect(),
        source: Default::default(),
    }))
}

fn number(name: &str) -> visual::authoring::PortDraft {
    field(name, Literal::Float(Default::default()))
}

fn ranges(fixture: &mut Fixture) -> Made<Ranges> {
    let of = fixture.declare(&Refactor::CreateStructure)?;
    fixture.rename(of, "Range")?;
    let fields = vec![number("radius"), number("pause")];
    fixture.plan_commit(&Refactor::SetFields { id: of, fields })?;
    let table = fixture.declare(&Refactor::CreateTable(of))?;
    fixture.rename(table, "Ranges")?;
    let what = rows(of, &["Melee", "Far"]);
    fixture.plan_commit(&Refactor::SetContent { id: table, what })?;
    let held = fixture.authoring.symbols().structure(of);
    let held = held.ok_or("no structure")?;
    let id = |at: usize| held.fields.get(at).map(|port| port.id).ok_or("no field");
    Ok(Ranges {
        of,
        table,
        radius: id(0)?,
        pause: id(1)?,
    })
}

/// A query and a tree that read the row `Melee` in every place that holds a cell.
fn readers(fixture: &mut Fixture) -> Outcome {
    let cell = |text: &str| CellRef::of(text).ok_or("no cell");
    let id = fixture.declare(&Refactor::CreateQuery)?;
    let mut query = Query::default();
    for (field, text) in [
        (QueryField::Generator, "annulus"),
        (QueryField::Number(0), "@Ranges.Melee.radius"),
    ] {
        query.set(field, text).map_err(ContentError::message)?;
    }
    let what = Box::new(Held::Query(query));
    fixture.plan_commit(&Refactor::SetContent { id, what })?;

    let id = fixture.declare(&Refactor::CreateStateTree)?;
    let mut tree = StateTree::new();
    tree.variables.push(TreeVariable {
        id: 0,
        name: "Seen".into(),
        start: TreeValue::Whole(0),
    });
    let root = tree.states.first_mut().ok_or("no root")?;
    let pause = cell("@Ranges.Melee.pause")?;
    root.tasks.push(TreeTask::WaitFor(pause.clone()));
    root.tasks.push(TreeTask::Game(GameTask {
        name: "Guard".into(),
        values: vec![Amount::Cell(cell("@Ranges.Melee.radius")?)],
    }));
    root.compares.push(TreeCompare {
        or: false,
        variable: 0,
        op: Compare::Less,
        value: Amount::Cell(cell("@Ranges.Melee.radius")?),
    });
    root.rules.push(TreeRule {
        id: 0,
        when: TreeWhen::AfterCell(pause),
        to: 0,
        priority: RulePriority::Normal,
        reselect: true,
    });
    let what = Box::new(Held::StateTree(tree));
    fixture.plan_commit(&Refactor::SetContent { id, what })?;
    Ok(())
}

fn text(fixture: &Fixture) -> Made<String> {
    let data = fixture.snapshot()?;
    Ok(encode(&data).map_err(|_| "the document did not encode")?)
}

/// How many times the document says each of these.
fn said(fixture: &Fixture, radius: &str, pause: &str) -> Made<(usize, usize)> {
    let text = text(fixture)?;
    Ok((text.matches(radius).count(), text.matches(pause).count()))
}

#[test]
fn a_renamed_row_table_or_column_is_followed_by_the_inputs_that_write_the_cell() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = ranges(&mut fixture)?;
    let function = fixture.declare(&Refactor::CreateFunction)?;
    fixture.plan_commit(&Refactor::SetSignature {
        id: function,
        inputs: Vec::from([number("TargetCell_Ranges__Melee__radius")]),
        outputs: Vec::new(),
    })?;
    fixture.plan_commit(&Refactor::RenameRow {
        table: held.table,
        row: 0,
        name: "Close".into(),
        calculations: Default::default(),
    })?;
    fixture.rename(held.table, "Reach")?;
    let zero = Literal::Float(Default::default());
    let fields = vec![
        port(Some(held.radius), "span", zero.clone()),
        port(Some(held.pause), "pause", zero),
    ];
    fixture.plan_commit(&Refactor::SetFields {
        id: held.of,
        fields,
    })?;
    let now = fixture.authoring.symbols().function(function);
    let input = now.and_then(|held| held.inputs.first());
    assert_eq!(
        input.map(|port| &*port.name),
        Some("TargetCell_Reach__Close__span")
    );
    Ok(())
}

#[test]
fn a_renamed_row_table_or_column_is_followed_by_every_cell() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = ranges(&mut fixture)?;
    readers(&mut fixture)?;
    assert_eq!(
        said(&fixture, "@Ranges.Melee.radius", "@Ranges.Melee.pause")?,
        (3, 2)
    );
    fixture.plan_commit(&Refactor::RenameRow {
        table: held.table,
        row: 0,
        name: "Close".into(),
        calculations: Default::default(),
    })?;
    assert_eq!(
        said(&fixture, "@Ranges.Close.radius", "@Ranges.Close.pause")?,
        (3, 2)
    );
    fixture.rename(held.table, "Reach")?;
    assert_eq!(
        said(&fixture, "@Reach.Close.radius", "@Reach.Close.pause")?,
        (3, 2)
    );
    let zero = Literal::Float(Default::default());
    let fields = vec![
        port(Some(held.radius), "span", zero.clone()),
        port(Some(held.pause), "pause", zero.clone()),
    ];
    fixture.plan_commit(&Refactor::SetFields {
        id: held.of,
        fields,
    })?;
    assert_eq!(
        said(&fixture, "@Reach.Close.span", "@Reach.Close.pause")?,
        (3, 2)
    );
    // A field renamed on its own is followed too, and it is one step of history.
    fixture.rename(held.pause, "rest")?;
    assert_eq!(
        said(&fixture, "@Reach.Close.span", "@Reach.Close.rest")?,
        (3, 2)
    );
    fixture.undo()?;
    assert_eq!(
        said(&fixture, "@Reach.Close.span", "@Reach.Close.pause")?,
        (3, 2)
    );
    Ok(())
}

/// A row may be called anything, and a cell is written between dots and spaces:
/// a name it cannot say would leave a document that does not open again.
#[test]
fn a_row_a_cell_reads_keeps_a_name_the_cell_can_say() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = ranges(&mut fixture)?;
    readers(&mut fixture)?;
    let before = text(&fixture)?;
    let renamed = |row: usize, name: &str| Refactor::RenameRow {
        table: held.table,
        row,
        name: name.into(),
        calculations: Default::default(),
    };
    for name in ["Very Close", "v1.5", "a@b", "say\"so"] {
        let taken = fixture.plan_commit(&renamed(0, name));
        assert!(taken.is_err(), "a cell cannot say {name:?}");
        assert_eq!(text(&fixture)?, before);
    }
    // The same when the table is in another document.
    let renaming = Renaming {
        subject: Subject::TableRow {
            of: "Range",
            table: "Ranges",
        },
        old: "Melee",
        new: "Very Close",
        calculations: &Calculations::new(),
    };
    assert!(fixture.authoring.plan_renamed(&renaming).is_err());
    // A row no cell reads takes any name.
    fixture.plan_commit(&renamed(1, "Very Far"))?;
    Ok(())
}

#[test]
fn what_a_cell_reads_is_not_taken_out() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = ranges(&mut fixture)?;
    readers(&mut fixture)?;
    let before = text(&fixture)?;
    let what = rows(held.of, &["Far"]);
    let id = held.table;
    let row = fixture.plan_commit(&Refactor::SetContent { id, what });
    assert!(row.is_err(), "the row Melee was taken out");
    let fields = vec![port(
        Some(held.pause),
        "pause",
        Literal::Float(Default::default()),
    )];
    let column = fixture.plan_commit(&Refactor::SetFields {
        id: held.of,
        fields,
    });
    assert!(column.is_err(), "the column radius was taken out");
    let table = fixture.plan_commit(&Refactor::Delete(held.table));
    assert!(table.is_err(), "the table was taken out");
    assert_eq!(text(&fixture)?, before);
    // What nothing reads goes.
    let what = rows(held.of, &["Melee"]);
    fixture.plan_commit(&Refactor::SetContent { id, what })?;
    Ok(())
}

/// Do in `reader` what one renaming given elsewhere asks of it.
fn take(reader: &mut Fixture, subject: Subject<'_>, old: &str, new: &str) -> Outcome {
    let renaming = Renaming {
        subject,
        old,
        new,
        calculations: &Calculations::new(),
    };
    let plan = reader.authoring.plan_renamed(&renaming);
    reader.commit(plan.map_err(|error| error.message())?)?;
    Ok(())
}

#[test]
fn a_cell_of_another_document_follows_the_new_names() -> Outcome {
    let mut tables = Fixture::numbered(1)?;
    let held = ranges(&mut tables)?;
    let mut reader = Fixture::numbered(2)?;
    readers(&mut reader)?;

    // What the interface works out from the two readings of the edited document.
    let before = Names::of(&tables.authoring);
    tables.plan_commit(&Refactor::RenameRow {
        table: held.table,
        row: 0,
        name: "Close".into(),
        calculations: Default::default(),
    })?;
    let zero = Literal::Float(Default::default());
    let fields = vec![
        port(Some(held.radius), "span", zero.clone()),
        port(Some(held.pause), "pause", zero),
    ];
    let id = held.of;
    tables.plan_commit(&Refactor::SetFields { id, fields })?;
    let renamed = before.renamed(&Names::of(&tables.authoring));
    let mut cells = 0;
    for renamed in &renamed {
        if let Renamed::Cell { part, old, new } = renamed {
            take(&mut reader, Subject::Cell(part.borrowed()), old, new)?;
            cells += 1;
        }
    }
    assert_eq!(cells, 2, "{renamed:?}");
    assert_eq!(
        said(&reader, "@Ranges.Close.span", "@Ranges.Close.pause")?,
        (3, 2)
    );
    // The table itself, and then a row as its panel renames it.
    let called = tables.authoring.called(held.table);
    let (subject, old) = called.ok_or("a table is not called")?;
    assert_eq!((subject, old), (Subject::Cell(CellPart::Table), "Ranges"));
    take(&mut reader, subject, "Ranges", "Reach")?;
    let panel = Subject::TableRow {
        of: "Range",
        table: "Reach",
    };
    take(&mut reader, panel, "Close", "Near")?;
    assert_eq!(
        said(&reader, "@Reach.Near.span", "@Reach.Near.pause")?,
        (3, 2)
    );
    Ok(())
}

#[test]
fn a_cell_of_another_document_keeps_its_row_in_use() -> Outcome {
    let mut tables = Fixture::numbered(1)?;
    let held = ranges(&mut tables)?;
    let mut reader = Fixture::numbered(2)?;
    readers(&mut reader)?;
    let cases = [(&["Far"][..], true), (&["Melee"][..], false)];
    for (names, taken) in cases {
        let what = rows(held.of, names);
        let before = Names::of(&tables.authoring);
        let id = held.table;
        tables.plan_commit(&Refactor::SetContent { id, what })?;
        assert!(before.lost(&Names::of(&tables.authoring)));
        let used = left_behind(&[before], &[&tables.authoring, &reader.authoring])?;
        assert_eq!(!used.is_empty(), taken, "{used:?}");
        tables.undo()?;
    }
    Ok(())
}
