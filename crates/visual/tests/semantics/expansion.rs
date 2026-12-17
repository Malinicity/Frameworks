//! Where the nodes of a body land when a use of it is expanded.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Extraction, Refactor};
use visual::document::GraphId;
use visual::graph::{Edit, Kind, NodeId, Pin, Position};

struct Collapsed {
    fixture: Fixture,
    usage: NodeId,
    body: GraphId,
    inside: [NodeId; 2],
}

fn collapsed() -> Made<Collapsed> {
    let mut fixture = Fixture::new()?;
    let first = fixture.place(Kind::SetHealth)?;
    let second = fixture.place(Kind::SetHealth)?;
    fixture.connect((first, Pin::Next), (second, Pin::Enter))?;
    let outcome = fixture.plan_commit(&Refactor::Extract {
        graph: fixture.main,
        nodes: Vec::from([first, second]),
        into: Extraction::Collapse,
    })?;
    let usage = outcome.node.ok_or("no collapsed node")?;
    let body = fixture.authoring.symbols().macros.first();
    let body = body.ok_or("no body")?.graph;
    let session = fixture.authoring.session(body).ok_or("no body graph")?;
    let held = session
        .graph()
        .nodes()
        .filter(|n| n.kind() == Kind::SetHealth);
    let held: Vec<NodeId> = held.map(|node| node.id()).collect();
    let [first, second] = held[..] else {
        return Err("the body does not hold both nodes".into());
    };
    Ok(Collapsed {
        fixture,
        usage,
        body,
        inside: [first, second],
    })
}

impl Collapsed {
    fn move_to(&mut self, graph: GraphId, node: NodeId, position: Position) -> Outcome {
        let session = self.fixture.authoring.session(graph).ok_or("no graph")?;
        let revision = session.revision();
        let edit = Edit::Move(node, position);
        let moved = self.fixture.authoring.edit(graph).apply(revision, edit);
        moved.map_err(|error| error.message())?;
        Ok(())
    }

    fn arrange(&mut self, body: [Position; 2], usage: Position) -> Outcome {
        for (node, position) in self.inside.into_iter().zip(body) {
            self.move_to(self.body, node, position)?;
        }
        self.move_to(self.fixture.main, self.usage, usage)
    }

    fn expansion(&self) -> Refactor {
        Refactor::ExpandNode {
            graph: self.fixture.main,
            node: self.usage,
        }
    }

    fn landed(&self) -> Made<Vec<(i32, i32)>> {
        let session = self.fixture.authoring.session(self.fixture.main);
        let nodes = session.ok_or("no graph")?.graph().nodes();
        let at = nodes.map(|node| (node.position().x(), node.position().y()));
        Ok(at.collect())
    }
}

#[test]
fn a_body_wider_than_half_the_coordinate_space_keeps_its_shape() -> Outcome {
    let mut c = collapsed()?;
    let body = [
        Position::new(i32::MIN, i32::MAX),
        Position::new(i32::MAX, i32::MIN),
    ];
    c.arrange(body, Position::new(i32::MIN, i32::MIN))?;
    c.fixture.plan_commit(&c.expansion())?;
    assert_eq!(c.landed()?, [(i32::MIN, i32::MAX), (i32::MAX, i32::MIN)]);
    Ok(())
}

#[test]
fn a_position_past_the_coordinate_space_refuses_the_expansion() -> Outcome {
    for usage in [
        Position::new(i32::MAX - 10, 0),
        Position::new(0, i32::MAX - 10),
    ] {
        let mut c = collapsed()?;
        c.arrange([Position::new(1, 1), Position::new(901, 901)], usage)?;
        let before = c.fixture.snapshot()?;
        let version = c.fixture.authoring.version();
        let refactor = c.expansion();
        let outcome = match c.fixture.authoring.plan(&refactor) {
            Ok(plan) => c.fixture.authoring.commit(plan).map(drop),
            Err(error) => Err(error),
        };
        assert!(outcome.is_err());
        assert_eq!(c.fixture.snapshot()?, before);
        assert!(c.fixture.authoring.is_at(&version));
    }
    Ok(())
}

#[test]
fn a_translation_towards_negative_coordinates_is_exact_and_reversible() -> Outcome {
    let mut c = collapsed()?;
    let body = [Position::new(500, 40), Position::new(900, -60)];
    c.arrange(body, Position::new(-2_000, -3_000))?;
    let before = c.landed()?;
    c.fixture.plan_commit(&c.expansion())?;
    let expanded = [(-2_000, -2_900), (-1_600, -3_000)];
    assert_eq!(c.landed()?, expanded);
    c.fixture.undo()?;
    assert_eq!(c.landed()?, before);
    c.fixture.redo()?;
    assert_eq!(c.landed()?, expanded);
    Ok(())
}
