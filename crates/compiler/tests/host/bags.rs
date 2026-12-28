//! Each row of the `Bag` table is a bag definition a bag can be made with or changed to.

use super::{sample, tables, whole, written};
use tables::{Said, text};
use visual::graph::{Literal, SymbolId};
use visual::semantic::{Held, Row, Symbols};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The sample with a second row of `Bag`, a copy of the first that says `said`.
fn stashed(said: &Said) -> Symbols {
    let mut symbols = sample();
    let width = SymbolId::new(401);
    for held in &mut symbols.contents {
        if let Held::Table(table) = &mut held.what
            && &*held.name == "Bag"
            && let Some(first) = table.rows.first().cloned()
        {
            let mut value = first.value;
            if let Literal::Record { fields, .. } = &mut value
                && let Some((_, wide)) = said.first()
            {
                let mut all = fields.to_vec();
                all.retain(|(id, _)| *id != width);
                all.insert(0, (width, wide.clone()));
                *fields = all.into();
            }
            table.rows.push(Row {
                name: "stash".into(),
                value,
            });
        }
    }
    symbols
}

/// The signatures the source binds the content to.
fn signed(source: &str) -> Vec<String> {
    source
        .split("0x")
        .zip(source.split("0x").skip(1))
        .filter(|(before, _)| {
            before.ends_with("with_schema(") || before.ends_with("memory_schema: ")
        })
        .filter_map(|(_, after)| after.get(..16).map(str::to_owned))
        .collect()
}

#[test]
fn every_row_of_the_bag_table_is_a_definition_and_the_first_one_is_the_default() -> Outcome {
    let source = written(&stashed(&vec![("Width", whole(10))]))?;
    let line = concat!(
        ".with_bags(&[(\"bag\", rules), (\"stash\", inventory_core::Rules { ",
        "grid: Some(inventory_core::Grid { width: 10, height: 6, may_turn: true }), ",
        "capacity: Some(inventory_core::Mass(6000)), max_items: 32 })]).ok()?",
    );
    assert!(source.contains(line), "{source}");
    assert!(source.contains("width: 8, height: 6"), "{source}");
    // A row added refuses no record of the earlier form.
    assert_eq!(signed(&source).len(), 3);
    assert_eq!(signed(&source), signed(&written(&sample())?));
    Ok(())
}

#[test]
fn a_later_row_that_is_no_bag_is_refused() {
    let refused = compiler::content(&stashed(&vec![("Width", whole(65))]));
    assert!(
        matches!(refused, Err(why) if why.contains("width")),
        "{refused:?}"
    );
}

#[test]
fn a_bag_that_was_renamed_is_reached_through_a_moved_row() -> Outcome {
    let mut symbols = stashed(&Vec::new());
    let columns = [("Class", text("")), ("Old", text("")), ("New", text(""))];
    let said = vec![
        ("Class", text("Bag")),
        ("Old", text("chest")),
        ("New", text("stash")),
    ];
    tables::add(&mut symbols, 20, "Moved", &columns, &[("a", said)]);
    let source = written(&symbols)?;
    let line = ".with_moved_bags(&[(\"chest\", \"stash\")])";
    assert!(source.contains(line), "{source}");
    Ok(())
}
