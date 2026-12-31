//! A field may name rows of the table of another structure: the link is kept
//! with the structure, saved, and followed when a row is renamed.

use super::support::{Fixture, Made, Outcome, field};
use visual::authoring::Refactor;
use visual::document::{decode, encode};
use visual::graph::{Element, Literal, SymbolId};
use visual::semantic::{Held, Row, Table};

struct Linked {
    motion: SymbolId,
    cards: SymbolId,
    motions: SymbolId,
    fields: [SymbolId; 3],
    table: SymbolId,
}

fn text(value: &str) -> Literal {
    Literal::Text(value.into())
}

fn texts(values: &[&str]) -> Literal {
    Literal::List {
        of: Element::Text,
        items: values.iter().map(|value| text(value)).collect(),
    }
}

/// A table of `rows`, each with the cells given, of the structure `of`.
fn table(of: SymbolId, rows: &[(&str, Vec<(SymbolId, Literal)>)]) -> Box<Held> {
    let row = |(name, cells): &(&str, Vec<(SymbolId, Literal)>)| Row {
        name: (*name).into(),
        value: Literal::Record {
            of,
            fields: cells.clone().into(),
        },
    };
    Box::new(Held::Table(Table {
        of,
        rows: rows.iter().map(row).collect(),
        source: Default::default(),
    }))
}

/// The table `Motions` with the rows `Light` and `Heavy`, and the table `Cards`
/// whose fields `motion` and `chain` name them.
fn linked(fixture: &mut Fixture) -> Made<Linked> {
    let motion = fixture.declare(&Refactor::CreateStructure)?;
    fixture.rename(motion, "Motion")?;
    let fields = vec![field("damage", Literal::Integer(1))];
    fixture.plan_commit(&Refactor::SetFields { id: motion, fields })?;
    let motions = fixture.declare(&Refactor::CreateTable(motion))?;
    fixture.rename(motions, "Motions")?;
    let what = table(motion, &[("Light", Vec::new()), ("Heavy", Vec::new())]);
    fixture.plan_commit(&Refactor::SetContent { id: motions, what })?;

    let cards = fixture.declare(&Refactor::CreateStructure)?;
    fixture.rename(cards, "Card")?;
    let fields = vec![
        field("motion", text("")),
        field("chain", texts(&[])),
        field("cost", Literal::Integer(1)),
    ];
    fixture.plan_commit(&Refactor::SetFields { id: cards, fields })?;
    let held = fixture.authoring.symbols().structure(cards);
    let ids: Vec<SymbolId> = held
        .ok_or("no structure")?
        .fields
        .iter()
        .map(|port| port.id)
        .collect();
    let fields: [SymbolId; 3] = ids.try_into().map_err(|_| "three fields")?;
    for id in &fields[..2] {
        let of = Some(motion);
        let field = *id;
        fixture.plan_commit(&Refactor::SetRowLink {
            id: cards,
            field,
            of,
        })?;
    }
    let table_id = fixture.declare(&Refactor::CreateTable(cards))?;
    fixture.rename(table_id, "Cards")?;
    let cells = vec![
        (fields[0], text("Heavy")),
        (fields[1], texts(&["Light", "Heavy"])),
    ];
    let what = table(cards, &[("Strike", cells)]);
    fixture.plan_commit(&Refactor::SetContent { id: table_id, what })?;
    Ok(Linked {
        motion,
        cards,
        motions,
        fields,
        table: table_id,
    })
}

fn saved(fixture: &Fixture) -> Made<String> {
    let data = fixture.snapshot()?;
    Ok(encode(&data).map_err(|_| "the document did not encode")?)
}

fn record(of: SymbolId, field: SymbolId) -> String {
    [
        "rows ",
        &field.number().to_string(),
        " ",
        &of.number().to_string(),
    ]
    .concat()
}

#[test]
fn a_link_is_saved_with_its_structure_and_read_back() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = linked(&mut fixture)?;
    let text = saved(&fixture)?;
    assert!(
        text.contains(&record(held.motion, held.fields[0])),
        "{text}"
    );
    let read = decode(&text).map_err(|_| "the document did not decode")?;
    let structure = read.symbols.structure(held.cards).ok_or("no structure")?;
    assert_eq!(structure.linked(held.fields[0]), Some(held.motion));
    assert_eq!(structure.linked(held.fields[1]), Some(held.motion));
    assert_eq!(structure.linked(held.fields[2]), None);
    assert_eq!(encode(&read).map_err(|_| "it did not encode")?, text);
    Ok(())
}

#[test]
fn only_a_text_or_a_list_or_set_of_texts_names_rows() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = linked(&mut fixture)?;
    let before = saved(&fixture)?;
    let refused = fixture.plan_commit(&Refactor::SetRowLink {
        id: held.cards,
        field: held.fields[2],
        of: Some(held.motion),
    });
    assert!(refused.is_err(), "a number was linked");
    assert_eq!(saved(&fixture)?, before);
    Ok(())
}

#[test]
fn a_renamed_row_is_followed_by_the_cells_that_name_it() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = linked(&mut fixture)?;
    fixture.plan_commit(&Refactor::RenameRow {
        table: held.motions,
        row: 1,
        name: "Crushing".into(),
        calculations: Default::default(),
    })?;
    let symbols = fixture.authoring.symbols();
    let cards = symbols
        .contents
        .iter()
        .find(|content| content.id == held.table);
    let row = cards
        .and_then(|content| content.table())
        .and_then(|table| table.rows.first())
        .ok_or("no row")?;
    let Literal::Record { fields, .. } = &row.value else {
        return Err("not a record".into());
    };
    let cell = |id| {
        fields
            .iter()
            .find(|(field, _)| *field == id)
            .map(|held| &held.1)
    };
    assert_eq!(cell(held.fields[0]), Some(&text("Crushing")));
    assert_eq!(cell(held.fields[1]), Some(&texts(&["Light", "Crushing"])));
    Ok(())
}

#[test]
fn a_link_goes_with_the_field_or_the_structure_it_names() -> Outcome {
    let mut fixture = Fixture::new()?;
    let held = linked(&mut fixture)?;
    fixture.plan_commit(&Refactor::Delete(held.table))?;
    fixture.plan_commit(&Refactor::Delete(held.motions))?;
    fixture.plan_commit(&Refactor::Delete(held.motion))?;
    let text = saved(&fixture)?;
    assert!(!text.contains("rows "), "{text}");
    Ok(())
}
