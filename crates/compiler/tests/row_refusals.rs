//! A refusal of a row of the rules says which table, which row and in which document.

#[path = "cases/support.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod support;
#[path = "tables/mod.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod tables;

use compiler::{Input, Origin, Reason, compile};
use support::{Fixture, Made, Outcome};
use tables::{Said, seconds, text};
use visual::authoring::Authoring;
use visual::graph::{Literal, SymbolId};

const DOCUMENT: u128 = 0x7A;

fn rules(effect: &str) -> Made<Authoring> {
    let fixture = Fixture::new(DOCUMENT)?;
    let mut data = fixture
        .authoring
        .snapshot()
        .map_err(|error| error.message())?;
    let tag: [(&str, Said<'_>); 1] = [("Event.Strike", Vec::new())];
    tables::add(&mut data.symbols, 90_000, "Tag", &[], &tag);
    let columns = [("Effect", text("")), ("Graph", text(""))];
    let rows = [
        ("Strike", vec![("Effect", text("Missing"))]),
        ("Mend", vec![("Effect", text(effect))]),
    ];
    let rows = if effect.is_empty() {
        &rows[1..]
    } else {
        &rows[..]
    };
    tables::add(&mut data.symbols, 92_000, "Ability", &columns, rows);
    // A document names each thing once, and a table is added under its structure's name.
    for held in &mut data.symbols.contents {
        held.name = [&*held.name, "Rows"].concat().into();
    }
    data.next_symbol = 10_100_000;
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}

fn refused(effect: &str, row: u32) -> Outcome {
    let document = rules(effect)?;
    let input = Input::project([&document])?;
    let Err(refusals) = compile(&input) else {
        return Err("the document was built".into());
    };
    let refusal = refusals.all().first().ok_or("no refusal")?;
    let Reason::TableContent { field, at, .. } = refusal.reason else {
        return Err(refusal.to_string().into());
    };
    assert!(!field);
    assert_eq!(at, row);
    let Some(Origin::Declaration { document, symbol }) = refusal.origin else {
        return Err("no place".into());
    };
    assert_eq!(document, DOCUMENT);
    assert!(symbol >= SymbolId::new(92_000), "{symbol:?}");
    Ok(())
}

/// Effects and abilities are declared under one set of names: the library that
/// holds both would refuse the second when the game loads it.
#[test]
fn an_effect_and_an_ability_of_one_name_are_refused() -> Outcome {
    let fixture = Fixture::new(DOCUMENT)?;
    let mut data = fixture
        .authoring
        .snapshot()
        .map_err(|error| error.message())?;
    let fields = [
        ("Policy", Literal::Integer(0)),
        ("Duration", seconds(0.0)),
        ("Period", seconds(0.0)),
        ("Grants", text("")),
    ];
    let effect: [(&str, Said<'_>); 1] = [("Strike", Vec::new())];
    tables::add(&mut data.symbols, 90_000, "Effect", &fields, &effect);
    let columns = [
        ("Effect", text("")),
        ("Graph", text("")),
        ("Target", Literal::Integer(0)),
        ("Cue", text("")),
        ("Cost", text("")),
        ("CostAmount", seconds(0.0)),
        ("Cooldown", seconds(0.0)),
        ("CooldownTag", text("")),
    ];
    let rows = [("Strike", vec![("Effect", text("Strike"))])];
    tables::add(&mut data.symbols, 92_000, "Ability", &columns, &rows);
    for held in &mut data.symbols.contents {
        held.name = [&*held.name, "Rows"].concat().into();
    }
    data.next_symbol = 10_100_000;
    let document = Authoring::restore(&data).map_err(|error| error.message())?;
    let Err(refusals) = compile(&Input::project([&document])?) else {
        return Err("the document was built".into());
    };
    let refusal = refusals.all().first().ok_or("no refusal")?;
    let said = refusal.to_string();
    let Reason::TableContent { why, at, .. } = refusal.reason else {
        return Err(said.into());
    };
    assert_eq!(at, 1, "{said}");
    assert!(why.contains("Effect") && why.contains("Ability"), "{said}");
    let Some(Origin::Declaration { symbol, .. }) = refusal.origin else {
        return Err("no place".into());
    };
    assert!(symbol >= SymbolId::new(92_000), "{symbol:?}");
    Ok(())
}

#[test]
fn an_ability_row_with_neither_effect_nor_graph_is_named() -> Outcome {
    refused("", 1)
}

#[test]
fn an_ability_row_that_names_no_effect_there_is_is_named() -> Outcome {
    refused("Missing", 1)
}
