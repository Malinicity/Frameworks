//! Leaving a form whose edits were never applied.

use super::{Outcome, act, selected, studio};
use crate::studio::declare::{Act, NewSymbol, PortEdit};
use visual::graph::GraphError;

#[test]
fn a_function_of_a_class_is_renamed_by_its_own_name() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Class));
    let class = selected(&studio)?;
    act(&mut studio, Act::Name("Door".into()));
    act(&mut studio, Act::CommitName);
    act(&mut studio, Act::Create(NewSymbol::Function));
    let function = selected(&studio)?;
    act(&mut studio, Act::Owner(Some(class)));
    act(&mut studio, Act::Name("press".into()));
    act(&mut studio, Act::CommitName);
    let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    let symbols = document.authoring().symbols();
    let graph = symbols
        .function(function)
        .ok_or(GraphError::Unresolved)?
        .graph;
    assert_eq!(document.authoring().name(graph), Some("Door.press"));
    Ok(())
}

#[test]
fn leaving_a_form_with_edits_that_were_not_applied_says_so() -> Outcome {
    const GONE: &str = "Edits that were not applied are gone";
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Function));
    let first = selected(&studio)?;
    act(&mut studio, Act::Create(NewSymbol::Function));
    let second = selected(&studio)?;
    // Looking away from an untouched form says nothing.
    act(&mut studio, Act::Select(first));
    act(&mut studio, Act::Select(second));
    assert_ne!(studio.status, GONE);
    act(&mut studio, Act::Port(false, PortEdit::Add));
    act(&mut studio, Act::Select(first));
    assert_eq!(studio.status, GONE);
    Ok(())
}
