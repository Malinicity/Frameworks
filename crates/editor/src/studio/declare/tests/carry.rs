//! Variables dragged from the project tree onto the graph.

use super::{Act, NewSymbol, Outcome, act, add, links, selected, send, studio};
use crate::studio::declare::Landing;
use crate::studio::{Message, Studio, WireAct, wires::Place};
use iced::Point;
use iced::keyboard::Modifiers;
use visual::authoring::Refactor;
use visual::graph::{DataType, Endpoint, GraphError, Kind, Position, SymbolId};
use visual::semantic::Scope;

/// A studio with one Boolean member variable of a class.
fn with_variable() -> Result<(Studio, SymbolId), GraphError> {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Class));
    let class = selected(&studio)?;
    act(&mut studio, Act::Create(NewSymbol::ClassMember(class)));
    let variable = selected(&studio)?;
    act(&mut studio, Act::Retype(DataType::Boolean));
    Ok((studio, variable))
}

fn land(
    studio: &mut Studio,
    variable: SymbolId,
    pin: Option<(Endpoint, bool)>,
    modifiers: Modifiers,
) {
    act(studio, Act::Carry(variable));
    let landing = Landing {
        tab: studio.workspace.active,
        revision: studio.session().revision(),
        place: Place {
            position: Position::new(400, 300),
            screen: Point::new(400.0, 300.0),
        },
        pin,
        modifiers,
    };
    act(studio, Act::Land(Some(landing)));
}

#[test]
fn a_value_that_is_only_read_is_never_offered_a_write() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Member));
    let constant = selected(&studio)?;
    land(&mut studio, constant, None, Modifiers::ALT);
    assert!(!kinds(&studio).contains(&Kind::Set(constant)));
    let authoring = studio.authoring().ok_or(GraphError::Unresolved)?;
    let offered = studio.declared_kinds(authoring);
    assert!(offered.iter().any(|(_, kind)| *kind == Kind::Get(constant)));
    assert!(!offered.iter().any(|(_, kind)| *kind == Kind::Set(constant)));
    Ok(())
}

/// A document made before may still say that one of its values can be written.
#[test]
fn a_document_value_that_says_it_is_writable_is_not_offered_a_write() -> Outcome {
    let mut studio = studio()?;
    let create = Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Integer,
    };
    let value = studio.refactor(&create, "Variable created");
    let value = value.ok_or(GraphError::Unresolved)?;
    land(&mut studio, value, None, Modifiers::ALT);
    assert!(kinds(&studio).is_empty());
    land(&mut studio, value, None, Modifiers::default());
    let offer = studio.offer.as_ref().ok_or(GraphError::NoChange)?;
    let labels: Vec<&str> = offer.choices.iter().map(|held| &*held.label).collect();
    assert_eq!(labels.len(), 1, "{labels:?}");
    Ok(())
}

fn kinds(studio: &Studio) -> Vec<Kind> {
    let nodes = studio.session().graph().nodes();
    nodes.map(|node| node.kind()).collect()
}

#[test]
fn letting_a_variable_go_with_a_key_reads_or_writes_it() -> Outcome {
    let (mut studio, variable) = with_variable()?;
    land(&mut studio, variable, None, Modifiers::CTRL);
    assert_eq!(kinds(&studio), [Kind::Get(variable)]);
    land(&mut studio, variable, None, Modifiers::ALT);
    assert_eq!(kinds(&studio), [Kind::Get(variable), Kind::Set(variable)]);
    Ok(())
}

#[test]
fn letting_it_go_without_a_key_asks_which() -> Outcome {
    let (mut studio, variable) = with_variable()?;
    land(&mut studio, variable, None, Modifiers::default());
    assert!(kinds(&studio).is_empty());
    let offer = studio.offer.as_ref().ok_or(GraphError::NoChange)?;
    let labels: Vec<&str> = offer.choices.iter().map(|held| &*held.label).collect();
    assert_eq!(labels.len(), 2);
    assert!(labels[0].starts_with("Get "), "{labels:?}");
    send(&mut studio, Message::Wire(WireAct::Choose(1)));
    assert_eq!(kinds(&studio), [Kind::Set(variable)]);
    Ok(())
}

#[test]
fn letting_it_go_on_an_input_reads_it_into_that_input() -> Outcome {
    let (mut studio, variable) = with_variable()?;
    let branch = add(&mut studio, Kind::Branch)?;
    let node = studio.session().graph().node(branch);
    let condition = node.and_then(|node| node.inputs().get(1).map(|spec| spec.pin));
    let pin = Endpoint {
        node: branch,
        pin: condition.ok_or(GraphError::InvalidPin)?,
    };
    land(
        &mut studio,
        variable,
        Some((pin, false)),
        Modifiers::default(),
    );
    assert_eq!(kinds(&studio), [Kind::Branch, Kind::Get(variable)]);
    assert_eq!(links(&studio), 1);
    Ok(())
}

#[test]
fn letting_it_go_away_from_the_canvas_does_nothing() -> Outcome {
    let (mut studio, variable) = with_variable()?;
    act(&mut studio, Act::Carry(variable));
    act(&mut studio, Act::Land(None));
    assert!(kinds(&studio).is_empty());
    assert!(studio.declarations.carried.is_none());
    Ok(())
}
