//! A value of the document is a constant: the editor offers nothing that
//! would change it.

use super::{Outcome, act, add, selected, studio};
use crate::studio::Studio;
use crate::studio::declare::{Act, NewSymbol};
use visual::authoring::Refactor;
use visual::graph::{DataType, Endpoint, GraphError, Kind, Pin};
use visual::semantic::{Scope, SymbolError};

fn offered(studio: &Studio) -> Result<Vec<String>, GraphError> {
    let document = studio.workspace.document();
    let document = document.ok_or(GraphError::Unresolved)?;
    let kinds = studio.declared_kinds(document.authoring());
    Ok(kinds.into_iter().map(|(label, _)| label).collect())
}

#[test]
fn a_document_value_once_writable_is_not_offered_a_set() -> Outcome {
    let mut studio = studio()?;
    let variable = Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Integer,
    };
    studio.refactor(&variable, "Variable created");
    let labels = offered(&studio)?;
    assert!(labels.iter().any(|label| label == "Get variable"));
    assert!(!labels.iter().any(|label| label == "Set variable"));
    Ok(())
}

#[test]
fn an_output_of_an_event_graph_is_not_promoted_and_says_why() -> Outcome {
    let mut studio = studio()?;
    let node = add(&mut studio, Kind::Literal(DataType::Integer))?;
    let endpoint = Endpoint {
        node,
        pin: Pin::Value,
    };
    act(&mut studio, Act::Promote(endpoint, true));
    assert_eq!(studio.status, SymbolError::ConstantValue.message());
    assert_eq!(studio.declarations.selected(), None);
    Ok(())
}

#[test]
fn a_signal_of_a_class_keeps_its_owner_and_a_name_the_engine_takes() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Class));
    let class = selected(&studio)?;
    act(&mut studio, Act::Create(NewSymbol::Signal(Some(class))));
    act(&mut studio, Act::Owner(None));
    assert_eq!(studio.status, SymbolError::SignalOwner.message());
    super::rename(&mut studio, "Hit");
    assert_eq!(studio.status, SymbolError::SignalName.message());
    Ok(())
}
