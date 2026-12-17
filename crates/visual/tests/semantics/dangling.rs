//! A type that is no longer declared keeps the connections that already carry
//! it and admits no new one, whichever operation proposes it.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Extraction, Refactor};
use visual::graph::{DataType, GraphError, Kind, NodeId, Pin};
use visual::semantic::Scope;

/// A read of one member into a write of another, both of a structure that is
/// deleted after they are connected.
fn connected_then_deleted() -> Made<(Fixture, NodeId, NodeId)> {
    let mut fixture = Fixture::new()?;
    let structure = fixture.declare(&Refactor::CreateStructure)?;
    let member = Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Struct(structure),
    };
    let source = fixture.declare(&member)?;
    let sink = fixture.declare(&member)?;
    let get = fixture.place(Kind::Get(source))?;
    let set = fixture.place(Kind::Set(sink))?;
    fixture.connect((get, Pin::Value), (set, Pin::Value))?;
    fixture.plan_commit(&Refactor::Delete(structure))?;
    assert_eq!(fixture.links(), 1);
    Ok((fixture, get, set))
}

#[test]
fn promoting_a_pin_of_a_deleted_type_is_refused() -> Outcome {
    let (mut fixture, get, _) = connected_then_deleted()?;
    let before = fixture.snapshot()?;
    let promote = Refactor::Promote {
        graph: fixture.main,
        endpoint: fixture.endpoint(get, Pin::Value),
        output: true,
    };
    let outcome = match fixture.authoring.plan(&promote) {
        Ok(plan) => fixture.authoring.commit(plan).map(drop),
        Err(error) => Err(error),
    };
    assert_eq!(
        outcome.err().map(|error| error.message()),
        Some(GraphError::Unresolved.message())
    );
    assert_eq!(fixture.snapshot()?, before);
    Ok(())
}

#[test]
fn collapsing_keeps_a_stored_connection_of_a_deleted_type() -> Outcome {
    let (mut fixture, _, set) = connected_then_deleted()?;
    let outcome = fixture.plan_commit(&Refactor::Extract {
        graph: fixture.main,
        nodes: Vec::from([set]),
        into: Extraction::Collapse,
    })?;
    let body = outcome.graph.ok_or("no body")?;
    assert_eq!(fixture.links(), 1);
    assert!(fixture.links_in(body) >= 1);
    Ok(())
}
