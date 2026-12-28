//! The control that shows a bag: a class of the cores of the game, which a
//! widget can only have when the game has items.

#[path = "../tables/mod.rs"]
#[allow(dead_code, reason = "the helpers this test has no use for")]
mod tables;

use super::super::support::{Fixture, Made, Outcome, port};
use super::{add, compiled, connect, engine, holds, menu, refused, set, text};
use compiler::{Input, Reason, compile};
use tables::Said;
use visual::authoring::Authoring;
use visual::document::{SCHEMA_VERSION, decode, encode};
use visual::graph::{Element, Literal};
use visual::semantic::{Symbols, WidgetClass, WidgetEdit, WidgetProperty, WidgetSignal};

fn whole(value: i64) -> Literal {
    Literal::Integer(value)
}

/// One kind of item and the bag that holds it.
fn items(symbols: &mut Symbols) {
    let state = Literal::List {
        of: Element::Integer,
        items: Box::new([]),
    };
    let item = [
        ("Width", whole(1)),
        ("Height", whole(1)),
        ("Mass", whole(0)),
        ("MaxStack", whole(1)),
        ("Slots", whole(0)),
        ("Fills", whole(0)),
        ("State", state),
    ];
    let rows: [(&str, Said); 1] = [("gem", vec![("Mass", whole(1))])];
    tables::add(symbols, 90_000, "Item", &item, &rows);
    let bag = [
        ("Width", whole(4)),
        ("Height", whole(2)),
        ("MayTurn", Literal::Boolean(true)),
        ("Capacity", whole(0)),
        ("MaxItems", whole(8)),
    ];
    tables::add(symbols, 90_100, "Bag", &bag, &[("bag", Vec::new())]);
}

fn with_items(authoring: &Authoring) -> Made<Authoring> {
    let mut data = authoring.snapshot().map_err(|_| "no snapshot")?;
    items(&mut data.symbols);
    // A document names each thing once, and a table is added under its structure's name.
    for held in &mut data.symbols.contents {
        if held.id.number() >= 90_000 {
            held.name = [&*held.name, "Rows"].concat().into();
        }
    }
    data.next_symbol = 10_100_000;
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}

#[test]
fn an_item_grid_is_the_class_of_the_cores_and_needs_the_items() -> Outcome {
    let mut fixture = Fixture::new(0xb1)?;
    let held = menu(&mut fixture)?;
    let grid = add(&mut fixture, held.widget, held.root, WidgetClass::ItemGrid)?;
    set(
        &mut fixture,
        held.widget,
        grid,
        WidgetProperty::CellSize(Some(64)),
    )?;
    let count = vec![port("at", whole(0))];
    let function = fixture.function("chosen", count, Vec::new())?;
    for signal in [
        WidgetSignal::ItemFocused,
        WidgetSignal::ItemActivated,
        WidgetSignal::ItemMoved,
        WidgetSignal::MoveRefused,
    ] {
        connect(&mut fixture, &held, grid, (signal, function.id))?;
    }

    // Without items the game links no class of the cores, and the control is named.
    let refusal = refused(&fixture)?;
    assert!(
        matches!(refusal.reason, Reason::Widget { node, .. } if node == grid.0),
        "{refusal}"
    );
    assert!(refusal.to_string().contains("table of Bag"), "{refusal}");

    fixture.authoring = with_items(&fixture.authoring)?;
    let generated = compiled(&fixture)?;
    let classes = text(&generated, "src/classes.rs")?;
    holds(
        classes,
        &[
            "rpg_godot::ItemGrid::new_alloc()",
            "bind_mut().set_cell_size(64);",
            "\"item_focused\"",
            "\"item_activated\"",
            "\"item_moved\"",
            "\"move_refused\"",
        ],
    );
    assert!(!classes.contains("godot::classes::ItemGrid"), "{classes}");
    holds(text(&generated, "Cargo.toml")?, &["rpg_godot = "]);
    Ok(())
}

#[test]
fn an_item_grid_is_written_in_the_document_and_refuses_what_it_is_not() -> Outcome {
    let mut fixture = Fixture::new(0xb2)?;
    let held = menu(&mut fixture)?;
    let grid = add(&mut fixture, held.widget, held.root, WidgetClass::ItemGrid)?;
    set(
        &mut fixture,
        held.widget,
        grid,
        WidgetProperty::CellSize(Some(32)),
    )?;

    let document = fixture.authoring.snapshot().map_err(|_| "no snapshot")?;
    assert_eq!(document.schema(), SCHEMA_VERSION);
    let written = encode(&document).map_err(|_| "it does not encode")?;
    let read = decode(&written).map_err(|_| "it does not decode")?;
    let id = held.widget;
    assert_eq!(read.symbols.content(id), document.symbols.content(id));
    assert_eq!(encode(&read).map_err(|_| "it does not encode")?, written);

    let before = fixture.authoring.symbols().content(id).cloned();
    for (node, property) in [
        (grid, WidgetProperty::CellSize(Some(7))),
        (grid, WidgetProperty::CellSize(Some(513))),
        (grid, WidgetProperty::Text("Bag".into())),
        (held.list, WidgetProperty::CellSize(Some(48))),
    ] {
        let edit = WidgetEdit::Set { node, property };
        let edit = visual::authoring::Refactor::EditWidget { id, edit };
        assert!(fixture.commit(&edit).is_err(), "{edit:?}");
    }
    assert_eq!(fixture.authoring.symbols().content(id), before.as_ref());
    Ok(())
}

#[test]
fn the_items_and_the_bag_of_an_item_grid_may_be_in_two_documents() -> Outcome {
    let mut fixture = Fixture::new(0xb3)?;
    let held = menu(&mut fixture)?;
    add(&mut fixture, held.widget, held.root, WidgetClass::ItemGrid)?;
    fixture.authoring = keeping(&with_items(&fixture.authoring)?, "Item")?;
    let other = Fixture::new(0xb4)?;
    let other = keeping(&with_items(&other.authoring)?, "Bag")?;

    let catalog = engine()?;
    let input = Input::project([&fixture.authoring, &other])?;
    let generated = compile(&input.against(Some(&catalog)))?;
    holds(
        text(&generated, "src/classes.rs")?,
        &["rpg_godot::ItemGrid::new_alloc()"],
    );
    Ok(())
}

/// `authoring` without the tables of `with_items` but the one of `table`.
fn keeping(authoring: &Authoring, table: &str) -> Made<Authoring> {
    let mut data = authoring.snapshot().map_err(|_| "no snapshot")?;
    let kept = [table, "Rows"].concat();
    let added = |name: &str| ["ItemRows", "BagRows"].contains(&name);
    let symbols = &mut data.symbols;
    symbols
        .contents
        .retain(|held| !added(&held.name) || *held.name == *kept);
    symbols
        .structures
        .retain(|held| !["Item", "Bag"].contains(&&*held.name) || *held.name == *table);
    Ok(Authoring::restore(&data).map_err(|error| error.message())?)
}
