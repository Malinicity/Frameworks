use super::*;
use crate::studio::declare::NewSymbol;
use visual::graph::{GraphError, Literal};

fn declared() -> Result<(Studio, SymbolId), GraphError> {
    let mut studio = Studio::new()?;
    let _ = studio.update(Message::Declare(Act::Create(NewSymbol::Member)));
    let id = studio.declarations.selected();
    Ok((studio, id.ok_or(GraphError::MissingNode)?))
}

fn value(studio: &Studio, id: SymbolId) -> Option<Literal> {
    let symbols = studio.workspace.document()?.authoring().symbols();
    Some(symbols.variable(id)?.default.clone())
}

fn write(studio: &mut Studio, act: fn(String) -> Act, text: &str) {
    let _ = studio.update(Message::Declare(act(String::from(text))));
}

#[test]
fn what_is_written_is_applied_when_another_thing_is_chosen() -> Result<(), GraphError> {
    let (mut studio, id) = declared()?;
    write(&mut studio, Act::Name, "speed");
    assert_ne!(
        studio
            .workspace
            .document()
            .and_then(|d| Some(d.authoring().symbols().variable(id)?.name.contains("speed"))),
        Some(true)
    );
    let _ = studio.update(Message::Select(None));
    let document = studio
        .workspace
        .document()
        .ok_or(GraphError::MissingNode)?;
    let variable = document.authoring().symbols().variable(id);
    assert!(variable.is_some_and(|variable| variable.name.contains("speed")));
    Ok(())
}

#[test]
fn escape_takes_back_what_is_written() -> Result<(), GraphError> {
    let (mut studio, id) = declared()?;
    let held = value(&studio, id);
    write(&mut studio, Act::Value, "true");
    let _ = studio.update(Message::Reference(Msg::Leave));
    let _ = studio.update(Message::Select(None));
    assert_eq!(value(&studio, id), held);
    Ok(())
}

#[test]
fn why_a_value_is_not_taken_outlives_its_field() -> Result<(), GraphError> {
    let (mut studio, id) = declared()?;
    let held = value(&studio, id);
    write(&mut studio, Act::Value, "not a value");
    let _ = studio.update(Message::Select(None));
    assert_eq!(value(&studio, id), held);
    assert_ne!(studio.status, "Ready");
    Ok(())
}
