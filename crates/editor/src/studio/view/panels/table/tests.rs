//! What the box over the grid of a table finds.

use super::finds;
use crate::studio::contents::{Msg, RowMsg};
use crate::studio::declare::{Act, NewSymbol, PortEdit};
use crate::studio::{Message, Studio};
use visual::graph::{DataType, GraphError};

#[test]
fn a_row_is_found_by_its_name_or_by_what_a_cell_shows() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    let act = |studio: &mut Studio, act| drop(studio.update(Message::Declare(act)));
    act(&mut studio, Act::Create(NewSymbol::Structure));
    let structure = studio.declarations.selected();
    let structure = structure.ok_or(GraphError::Unresolved)?;
    act(&mut studio, Act::Port(false, PortEdit::Add));
    let price = PortEdit::Name(0, String::from("price"));
    act(&mut studio, Act::Port(false, price));
    let whole = PortEdit::Type(0, DataType::Integer);
    act(&mut studio, Act::Port(false, whole));
    act(&mut studio, Act::ApplySignature);
    act(&mut studio, Act::Create(NewSymbol::Table(structure)));
    let add = Message::Content(Msg::Rows(RowMsg::Add));
    drop(studio.update(add));

    let table = studio.content().and_then(|held| held.table());
    let table = table.ok_or(GraphError::Unresolved)?;
    let row = table.rows.first().ok_or(GraphError::Unresolved)?;
    let document = studio.workspace.document();
    let authoring = document.ok_or(GraphError::Unresolved)?.authoring();
    let symbols = authoring.symbols();
    let fields = &symbols
        .structure(table.of)
        .ok_or(GraphError::Unresolved)?
        .fields;
    let found = |filter| finds(symbols, fields, row, filter);
    assert!(found(""));
    assert!(found("row"));
    assert!(found("0"), "the cell of the price shows 0");
    assert!(!found("sword"));
    Ok(())
}
