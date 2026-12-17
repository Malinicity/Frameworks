//! Edits that place or remove a node and move connections in one step.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::Refactor;
use visual::graph::{
    DataType, End, Endpoint, GraphError, Kind, NodeId, Pin, Position, Rewire, ValueType,
};

impl Fixture {
    fn rewire(
        &mut self,
        place: Option<Kind>,
        rewire: &Rewire,
    ) -> Result<Option<NodeId>, GraphError> {
        let session = self.authoring.session(self.main);
        let revision = session.ok_or(GraphError::StaleRevision)?.revision();
        let place = place.map(|kind| (kind, Position::new(150, 0)));
        self.authoring
            .edit(self.main)
            .rewire(revision, place, rewire)
    }

    fn linked(&self, from: (NodeId, Pin), to: (NodeId, Pin)) -> bool {
        let session = self.authoring.session(self.main);
        let (from, to) = (self.endpoint(from.0, from.1), self.endpoint(to.0, to.1));
        session.is_some_and(|session| {
            let mut edges = session.graph().edges();
            edges.any(|link| link.from == from && link.to == to)
        })
    }
}

fn at(node: NodeId, pin: Pin) -> End {
    End::At(Endpoint { node, pin })
}

/// Two events of execution, one leading to the other.
fn step() -> Made<(Fixture, NodeId, NodeId)> {
    let mut fixture = Fixture::new()?;
    let first = fixture.place(Kind::Damage)?;
    let last = fixture.place(Kind::Death)?;
    fixture.connect((first, Pin::Next), (last, Pin::Enter))?;
    Ok((fixture, first, last))
}

#[test]
fn a_node_is_placed_into_an_execution_connection() -> Outcome {
    let (mut fixture, first, last) = step()?;
    let split = Rewire {
        link: Vec::from([
            (at(first, Pin::Next), End::Placed),
            (End::Placed, at(last, Pin::Enter)),
        ]),
        ..Rewire::default()
    };
    let placed = fixture.rewire(Some(Kind::Print), &split);
    let placed = placed.map_err(GraphError::message)?.ok_or("not placed")?;
    assert!(fixture.linked((first, Pin::Next), (placed, Pin::Enter)));
    assert!(fixture.linked((placed, Pin::Next), (last, Pin::Enter)));
    assert_eq!(fixture.links(), 2);
    Ok(())
}

#[test]
fn one_undo_removes_the_node_and_restores_the_connection() -> Outcome {
    let (mut fixture, first, last) = step()?;
    let split = Rewire {
        link: Vec::from([
            (at(first, Pin::Next), End::Placed),
            (End::Placed, at(last, Pin::Enter)),
        ]),
        ..Rewire::default()
    };
    let placed = fixture.rewire(Some(Kind::Print), &split);
    placed.map_err(GraphError::message)?;
    fixture.undo()?;
    assert_eq!((fixture.nodes(), fixture.links()), (2, 1));
    assert!(fixture.linked((first, Pin::Next), (last, Pin::Enter)));
    fixture.redo()?;
    assert_eq!((fixture.nodes(), fixture.links()), (3, 2));
    assert!(!fixture.linked((first, Pin::Next), (last, Pin::Enter)));
    Ok(())
}

#[test]
fn a_step_that_cannot_be_completed_changes_nothing() -> Outcome {
    let mut fixture = Fixture::new()?;
    let whole = fixture.place(Kind::Literal(DataType::Integer))?;
    let text = fixture.place(Kind::Print)?;
    let before = fixture.snapshot()?;
    let convert = Rewire {
        link: Vec::from([
            (at(whole, Pin::Value), End::Placed),
            (End::Placed, at(text, Pin::Message)),
        ]),
        ..Rewire::default()
    };
    let refused = fixture.rewire(Some(Kind::ToFloat), &convert);
    assert!(refused.is_err());
    let after = fixture.snapshot()?;
    let content = |data: &visual::document::DocumentData| {
        let graph = data.graphs.first();
        graph.map(|graph| (graph.data.nodes.clone(), graph.data.edges.clone()))
    };
    assert_eq!(content(&before), content(&after));
    Ok(())
}

#[test]
fn a_converter_joins_an_integer_to_a_float_input() -> Outcome {
    let mut fixture = Fixture::new()?;
    let whole = fixture.place(Kind::Literal(DataType::Integer))?;
    let sum = fixture.place(Kind::Add)?;
    let convert = Rewire {
        link: Vec::from([
            (at(whole, Pin::Value), End::Placed),
            (End::Placed, at(sum, Pin::Right)),
        ]),
        ..Rewire::default()
    };
    let placed = fixture.rewire(Some(Kind::ToFloat), &convert);
    let placed = placed.map_err(GraphError::message)?.ok_or("not placed")?;
    assert!(fixture.linked((placed, Pin::Result), (sum, Pin::Right)));
    fixture.undo()?;
    assert_eq!((fixture.nodes(), fixture.links()), (2, 0));
    Ok(())
}

#[test]
fn the_pin_of_the_exact_type_is_preferred() -> Outcome {
    let mut fixture = Fixture::new()?;
    let flag = fixture.place(Kind::Boolean)?;
    let dragged = Rewire {
        link: Vec::from([(at(flag, Pin::Value), End::Placed)]),
        ..Rewire::default()
    };
    let placed = fixture.rewire(Some(Kind::Branch), &dragged);
    let placed = placed.map_err(GraphError::message)?.ok_or("not placed")?;
    assert!(fixture.linked((flag, Pin::Value), (placed, Pin::Condition)));
    Ok(())
}

#[test]
fn connections_move_to_another_pin_together() -> Outcome {
    let mut fixture = Fixture::new()?;
    let old = fixture.place(Kind::Constant)?;
    let new = fixture.place(Kind::Constant)?;
    let sum = fixture.place(Kind::Add)?;
    fixture.connect((old, Pin::Value), (sum, Pin::Left))?;
    fixture.connect((old, Pin::Value), (sum, Pin::Right))?;
    let transfer = Rewire::default();
    let session = fixture.authoring.session(fixture.main).ok_or("no graph")?;
    let from = fixture.endpoint(old, Pin::Value);
    let to = fixture.endpoint(new, Pin::Value);
    let transfer = transfer.moving(session.graph(), from, true, to);
    fixture
        .rewire(None, &transfer)
        .map_err(GraphError::message)?;
    assert!(fixture.linked((new, Pin::Value), (sum, Pin::Left)));
    assert!(fixture.linked((new, Pin::Value), (sum, Pin::Right)));
    assert_eq!(fixture.links(), 2);
    fixture.undo()?;
    assert!(fixture.linked((old, Pin::Value), (sum, Pin::Left)));
    Ok(())
}

#[test]
fn if_one_connection_cannot_move_none_does() -> Outcome {
    let mut fixture = Fixture::new()?;
    let old = fixture.place(Kind::Constant)?;
    let new = fixture.place(Kind::Constant)?;
    let sum = fixture.place(Kind::Add)?;
    fixture.connect((old, Pin::Value), (sum, Pin::Left))?;
    let other = fixture.place(Kind::Boolean)?;
    let session = fixture.authoring.session(fixture.main).ok_or("no graph")?;
    let from = fixture.endpoint(old, Pin::Value);
    let wrong = fixture.endpoint(other, Pin::Value);
    let transfer = Rewire::default().moving(session.graph(), from, true, wrong);
    assert!(fixture.rewire(None, &transfer).is_err());
    assert!(fixture.linked((old, Pin::Value), (sum, Pin::Left)));
    assert!(!fixture.linked((new, Pin::Value), (sum, Pin::Left)));
    Ok(())
}

#[test]
fn an_occupied_input_names_the_connection_a_new_one_would_replace() -> Outcome {
    let mut fixture = Fixture::new()?;
    let old = fixture.place(Kind::Constant)?;
    let new = fixture.place(Kind::Constant)?;
    let sum = fixture.place(Kind::Add)?;
    fixture.connect((old, Pin::Value), (sum, Pin::Left))?;
    let session = fixture.authoring.session(fixture.main).ok_or("no graph")?;
    let graph = session.graph();
    let value = fixture.endpoint(new, Pin::Value);
    let taken = graph.replaced_by(value, fixture.endpoint(sum, Pin::Left));
    let from = taken.map(|link| link.from);
    assert_eq!(from, Some(fixture.endpoint(old, Pin::Value)));
    let free = graph.replaced_by(value, fixture.endpoint(sum, Pin::Right));
    assert_eq!(free, None);
    Ok(())
}

#[test]
fn an_execution_output_that_leads_somewhere_names_what_it_would_leave() -> Outcome {
    let (mut fixture, first, last) = step()?;
    let other = fixture.place(Kind::Death)?;
    let session = fixture.authoring.session(fixture.main).ok_or("no graph")?;
    let next = fixture.endpoint(first, Pin::Next);
    let taken = session
        .graph()
        .replaced_by(next, fixture.endpoint(other, Pin::Enter));
    assert_eq!(
        taken.map(|link| link.to),
        Some(fixture.endpoint(last, Pin::Enter))
    );
    Ok(())
}

#[test]
fn a_step_between_two_others_is_removed_and_bridged() -> Outcome {
    let (mut fixture, first, last) = step()?;
    let middle = fixture.place(Kind::Death)?;
    fixture.connect((first, Pin::Next), (middle, Pin::Enter))?;
    fixture.connect((middle, Pin::Next), (last, Pin::Enter))?;
    let session = fixture.authoring.session(fixture.main).ok_or("no graph")?;
    let bypass = session.graph().bypass(middle).ok_or("no bypass")?;
    fixture.rewire(None, &bypass).map_err(GraphError::message)?;
    assert_eq!((fixture.nodes(), fixture.links()), (2, 1));
    assert!(fixture.linked((first, Pin::Next), (last, Pin::Enter)));
    fixture.undo()?;
    assert_eq!((fixture.nodes(), fixture.links()), (3, 2));
    Ok(())
}

#[test]
fn a_node_that_branches_has_no_bypass() -> Outcome {
    let mut fixture = Fixture::new()?;
    let first = fixture.place(Kind::Damage)?;
    let branch = fixture.place(Kind::Branch)?;
    let yes = fixture.place(Kind::Death)?;
    let no = fixture.place(Kind::Death)?;
    fixture.connect((first, Pin::Next), (branch, Pin::Enter))?;
    fixture.connect((branch, Pin::True), (yes, Pin::Enter))?;
    fixture.connect((branch, Pin::False), (no, Pin::Enter))?;
    let session = fixture.authoring.session(fixture.main).ok_or("no graph")?;
    assert!(session.graph().bypass(branch).is_none());
    Ok(())
}

#[test]
fn a_node_whose_result_is_read_has_no_bypass() -> Outcome {
    let mut fixture = Fixture::new()?;
    let value = fixture.place(Kind::Constant)?;
    let convert = fixture.place(Kind::Add)?;
    let sum = fixture.place(Kind::Add)?;
    fixture.connect((value, Pin::Value), (convert, Pin::Left))?;
    fixture.connect((convert, Pin::Result), (sum, Pin::Left))?;
    let session = fixture.authoring.session(fixture.main).ok_or("no graph")?;
    assert!(session.graph().bypass(convert).is_none());
    Ok(())
}

#[test]
fn a_reroute_read_in_one_place_is_bridged() -> Outcome {
    let mut fixture = Fixture::new()?;
    let value = fixture.place(Kind::Constant)?;
    let route = fixture.place(Kind::Reroute)?;
    let sum = fixture.place(Kind::Add)?;
    fixture.connect((value, Pin::Value), (route, Pin::In))?;
    fixture.connect((route, Pin::Out), (sum, Pin::Left))?;
    let session = fixture.authoring.session(fixture.main).ok_or("no graph")?;
    let bypass = session.graph().bypass(route).ok_or("no bypass")?;
    fixture.rewire(None, &bypass).map_err(GraphError::message)?;
    assert!(fixture.linked((value, Pin::Value), (sum, Pin::Left)));
    Ok(())
}

#[test]
fn a_reroute_carries_the_type_it_is_made_for() -> Outcome {
    for (ty, expected) in [
        (None, ValueType::Execution),
        (Some(DataType::Text), ValueType::TEXT),
        (Some(DataType::Integer), ValueType::INTEGER),
    ] {
        let mut fixture = Fixture::new()?;
        let route = fixture.place(Kind::Relay(ty))?;
        let session = fixture.authoring.session(fixture.main).ok_or("no graph")?;
        let node = session.graph().node(route).ok_or("no node")?;
        let pins = node.inputs().iter().chain(node.outputs());
        let types: Vec<ValueType> = pins.map(|spec| spec.ty).collect();
        assert_eq!(types, [expected, expected]);
    }
    Ok(())
}

#[test]
fn a_reroute_of_a_declared_type_resolves_against_the_document() -> Outcome {
    let mut fixture = Fixture::new()?;
    let structure = fixture.declare(&Refactor::CreateStructure)?;
    let ty = DataType::Struct(structure);
    let route = fixture.place(Kind::Relay(Some(ty)))?;
    assert_eq!((fixture.inputs(route), fixture.outputs(route)), (1, 1));
    Ok(())
}

#[test]
fn typed_reroutes_are_saved() -> Outcome {
    let mut fixture = Fixture::new()?;
    let structure = fixture.declare(&Refactor::CreateStructure)?;
    for ty in [
        None,
        Some(DataType::Text),
        Some(DataType::Struct(structure)),
    ] {
        fixture.place(Kind::Relay(ty))?;
    }
    let reopened = fixture.reopened()?;
    let kinds = |data: &visual::document::DocumentData| {
        let graph = data.graphs.first();
        graph.map(|graph| {
            let nodes = graph.data.nodes.iter();
            nodes.map(|node| node.kind).collect::<Vec<_>>()
        })
    };
    assert_eq!(kinds(&reopened), kinds(&fixture.snapshot()?));
    assert_eq!(kinds(&reopened).map(|kinds| kinds.len()), Some(3));
    Ok(())
}
