//! The value a node gives to its own input, which holds while nothing is
//! connected to it.

use crate::support::{Fixture, Outcome, field};
use visual::authoring::{CaseDraft, Code, Refactor};
use visual::document::encode;
use visual::graph::{DataType, Edit, Endpoint, GraphError, Kind, Literal, NodeId, Pin, SymbolId};

type Made<T> = Result<T, Box<dyn std::error::Error>>;

fn given(fixture: &Fixture, node: NodeId, pin: Pin) -> Option<Literal> {
    let session = fixture.authoring.session(fixture.main)?;
    session.graph().node(node)?.given(pin).cloned()
}

fn give(
    fixture: &mut Fixture,
    at: (NodeId, Pin),
    value: Option<Literal>,
) -> Result<(), GraphError> {
    let input = Endpoint {
        node: at.0,
        pin: at.1,
    };
    fixture.edit(Edit::Give(input, value))
}

/// A structure with one field, and a node that makes it.
fn crate_of(fixture: &mut Fixture, held: Literal) -> Made<(SymbolId, SymbolId, NodeId)> {
    let id = fixture.declare(&Refactor::CreateStructure)?;
    let fields = Vec::from([field("count", held)]);
    fixture.plan_commit(&Refactor::SetFields { id, fields })?;
    let made = fixture.authoring.symbols().structure(id);
    let count = made
        .and_then(|item| item.fields.first())
        .ok_or("no field")?;
    let count = count.id;
    Ok((id, count, fixture.place(Kind::Make(id))?))
}

#[test]
fn it_is_kept_undone_and_read_back_and_a_connection_hides_it() -> Outcome {
    let mut fixture = Fixture::new()?;
    let node = fixture.place(Kind::AddInteger)?;
    let at = (node, Pin::Left);
    let plain = encode(&fixture.snapshot()?).map_err(|error| error.problem.message())?;
    assert!(!plain.contains(" with "));
    give(&mut fixture, at, Some(Literal::Integer(7))).map_err(GraphError::message)?;
    let again = give(&mut fixture, at, Some(Literal::Integer(7)));
    assert_eq!(again, Err(GraphError::NoChange));
    let other = give(&mut fixture, at, Some(Literal::Boolean(true)));
    assert_eq!(other, Err(GraphError::InvalidLiteral));

    let saved = fixture.snapshot()?;
    assert_eq!(fixture.reopened()?, saved);
    fixture.undo()?;
    assert_eq!(given(&fixture, node, Pin::Left), None);
    fixture.redo()?;

    let from = fixture.place(Kind::Literal(DataType::Integer))?;
    fixture.connect((from, Pin::Value), at)?;
    assert_eq!(given(&fixture, node, Pin::Left), Some(Literal::Integer(7)));
    give(&mut fixture, at, None).map_err(GraphError::message)?;
    assert_eq!(given(&fixture, node, Pin::Left), None);
    Ok(())
}

#[test]
fn an_input_that_changes_its_type_lets_go_of_it_and_undo_brings_it_back() -> Outcome {
    let mut fixture = Fixture::new()?;
    let (id, count, node) = crate_of(&mut fixture, Literal::Integer(0))?;
    let pin = Pin::Port(count);
    give(&mut fixture, (node, pin), Some(Literal::Integer(3))).map_err(GraphError::message)?;
    let mut held = field("count", Literal::Text("".into()));
    held.id = Some(count);
    let fields = Vec::from([held]);
    fixture.plan_commit(&Refactor::SetFields { id, fields })?;
    assert_eq!(given(&fixture, node, pin), None);
    let text = encode(&fixture.snapshot()?).map_err(|error| error.problem.message())?;
    assert!(!text.contains(" with "), "{text}");
    fixture.undo()?;
    assert_eq!(given(&fixture, node, pin), Some(Literal::Integer(3)));
    Ok(())
}

#[test]
fn a_case_that_is_removed_leaves_the_input_without_a_value() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = fixture.declare(&Refactor::CreateEnumeration)?;
    let draft = |id, name: &str| CaseDraft {
        id,
        name: name.into(),
    };
    let cases = Vec::from([draft(None, "fire"), draft(None, "ice")]);
    fixture.plan_commit(&Refactor::SetCases { id, cases })?;
    let held = fixture.authoring.symbols().enumeration(id);
    let cases = held.map(|held| held.cases.iter().map(|case| case.id).collect::<Vec<_>>());
    let Some([fire, ice]) = cases.as_deref() else {
        return Err("expected two cases".into());
    };
    let (fire, ice) = (*fire, *ice);
    let node = fixture.place(Kind::Equal(id))?;
    for (pin, case) in [(Pin::Left, fire), (Pin::Right, ice)] {
        let value = Literal::Case { of: id, case };
        give(&mut fixture, (node, pin), Some(value)).map_err(GraphError::message)?;
    }
    let missing = |fixture: &Fixture| -> Vec<Option<Pin>> {
        let found = fixture.authoring.diagnostics().into_iter();
        let found = found.filter(|item| item.code == Code::MissingValue);
        found.map(|item| item.pin).collect()
    };
    assert_eq!(missing(&fixture), []);
    let cases = Vec::from([draft(Some(ice), "ice")]);
    fixture.plan_commit(&Refactor::SetCases { id, cases })?;
    assert_eq!(missing(&fixture), [Some(Pin::Left)]);
    fixture.undo()?;
    assert_eq!(missing(&fixture), []);
    Ok(())
}
