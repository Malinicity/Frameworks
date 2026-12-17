//! A rewrite is admitted as the graph it would leave behind.

use super::{Rewrite, Wire};
use crate::graph::{Edit, Endpoint, GraphError, Kind, NodeId, Pin, Position, Session};

type Outcome = Result<(), GraphError>;

struct Fixture {
    session: Session,
}

impl Fixture {
    fn new() -> Result<Self, GraphError> {
        Ok(Self {
            session: Session::new(32, 64)?,
        })
    }

    fn place(&mut self, kind: Kind) -> Result<NodeId, GraphError> {
        let edit = Edit::Add(kind, Position::new(0, 0));
        let placed = self.session.apply(self.session.revision(), edit)?;
        placed.ok_or(GraphError::MissingNode)
    }

    fn connect(&mut self, from: Endpoint, to: Endpoint) -> Outcome {
        let edit = Edit::Connect(from, to);
        self.session.apply(self.session.revision(), edit)?;
        Ok(())
    }

    fn admits(&self, connect: &[(Endpoint, Endpoint)], delete: &[NodeId]) -> Outcome {
        let wire = |(from, to): &(Endpoint, Endpoint)| (Wire::Existing(*from), Wire::Existing(*to));
        self.session.admits(&Rewrite {
            delete: delete.to_vec(),
            connect: connect.iter().map(wire).collect(),
            ..Rewrite::default()
        })
    }
}

const fn at(node: NodeId, pin: Pin) -> Endpoint {
    Endpoint { node, pin }
}

#[test]
fn two_producers_for_one_input_are_refused() -> Outcome {
    let mut f = Fixture::new()?;
    let a = f.place(Kind::Health)?;
    let b = f.place(Kind::Constant)?;
    let sum = f.place(Kind::Add)?;
    let input = at(sum, Pin::Left);
    let proposals = [(at(a, Pin::Value), input), (at(b, Pin::Value), input)];
    assert!(f.admits(&proposals, &[]).is_err());
    Ok(())
}

#[test]
fn two_destinations_for_one_execution_output_are_refused() -> Outcome {
    let mut f = Fixture::new()?;
    let start = f.place(Kind::Damage)?;
    let one = f.place(Kind::Death)?;
    let two = f.place(Kind::Death)?;
    let output = at(start, Pin::Next);
    let proposals = [(output, at(one, Pin::Enter)), (output, at(two, Pin::Enter))];
    assert!(f.admits(&proposals, &[]).is_err());
    Ok(())
}

#[test]
fn two_predecessors_for_one_execution_input_are_admitted() -> Outcome {
    let mut f = Fixture::new()?;
    let one = f.place(Kind::Death)?;
    let two = f.place(Kind::Death)?;
    let join = f.place(Kind::Death)?;
    let input = at(join, Pin::Enter);
    f.admits(
        &[(at(one, Pin::Next), input), (at(two, Pin::Next), input)],
        &[],
    )
}

#[test]
fn a_data_cycle_closed_with_a_stored_connection_is_refused() -> Outcome {
    let mut f = Fixture::new()?;
    let first = f.place(Kind::Add)?;
    let second = f.place(Kind::Add)?;
    f.connect(at(first, Pin::Result), at(second, Pin::Left))?;
    let back = [(at(second, Pin::Result), at(first, Pin::Left))];
    assert_eq!(f.admits(&back, &[]), Err(GraphError::DataCycle));
    Ok(())
}

#[test]
fn a_data_cycle_among_the_proposals_is_refused() -> Outcome {
    let mut f = Fixture::new()?;
    let first = f.place(Kind::Add)?;
    let second = f.place(Kind::Add)?;
    let both = [
        (at(first, Pin::Result), at(second, Pin::Left)),
        (at(second, Pin::Result), at(first, Pin::Left)),
    ];
    assert_eq!(f.admits(&both, &[]), Err(GraphError::DataCycle));
    Ok(())
}

#[test]
fn a_connection_to_a_deleted_node_is_refused() -> Outcome {
    let mut f = Fixture::new()?;
    let start = f.place(Kind::Damage)?;
    let end = f.place(Kind::Death)?;
    let link = [(at(start, Pin::Next), at(end, Pin::Enter))];
    assert!(f.admits(&link, &[end]).is_err());
    assert!(f.admits(&link, &[start]).is_err());
    Ok(())
}

#[test]
fn a_pin_that_does_not_exist_is_refused() -> Outcome {
    let mut f = Fixture::new()?;
    let start = f.place(Kind::Damage)?;
    let end = f.place(Kind::Death)?;
    let link = [(at(start, Pin::Next), at(end, Pin::Value))];
    assert_eq!(f.admits(&link, &[]), Err(GraphError::InvalidPin));
    Ok(())
}
