//! A node of the first catalog gives its place to one that has a meaning.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Refactor, replacements};
use visual::graph::{DataType, Edit, FrameRect, Kind, Pin, Position, Relation};

#[test]
fn the_replacement_keeps_the_wires_the_comment_and_the_name_in_one_step() -> Outcome {
    let mut fixture = Fixture::new()?;
    let sum = fixture.place(Kind::Add)?;
    let old = fixture.place(Kind::Compare)?;
    let branch = fixture.place(Kind::Branch)?;
    fixture.connect((sum, Pin::Result), (old, Pin::Left))?;
    fixture.connect((old, Pin::Result), (branch, Pin::Condition))?;
    fixture
        .edit(Edit::Rename(old, String::from("Is it over?")))
        .map_err(|error| error.message())?;
    let graph = fixture.main;
    let session = fixture.authoring.session(graph).ok_or("no graph")?;
    let around = FrameRect::new(Position::new(-100, -100), 4000, 900);
    let around = around.map_err(|error| error.message())?;
    let revision = session.revision();
    let edit = fixture.authoring.edit(graph);
    edit.add_frame(revision, "Ending", around, &[old])
        .map_err(|error| error.message())?;
    let drawn = |fixture: &Fixture| -> Made<_> {
        let data = fixture.snapshot()?.graphs;
        let data = data.into_iter().next().ok_or("no graph")?.data;
        Ok((data.nodes, data.edges, data.frames))
    };
    let before = drawn(&fixture)?;

    let kind = Kind::Relate(Relation::LessOrEqual, DataType::Float);
    let node = old;
    fixture.plan_commit(&Refactor::Replace { graph, node, kind })?;
    let session = fixture.authoring.session(graph).ok_or("no graph")?;
    let held = session.graph();
    assert!(held.node(old).is_none());
    let placed = held.nodes().find(|node| node.kind() == kind);
    let placed = placed.ok_or("nothing took its place")?;
    assert_eq!(placed.title(), "Is it over?");
    let touches =
        |link: &visual::graph::Link| link.from.node == placed.id() || link.to.node == placed.id();
    assert_eq!(held.edges().filter(touches).count(), 2);
    let comment = held.frames().next().ok_or("no comment")?;
    assert!(comment.has_member(placed.id()));

    fixture.undo()?;
    assert_eq!(drawn(&fixture)?, before);
    Ok(())
}

#[test]
fn only_what_means_the_same_is_put_in_its_place() -> Outcome {
    let mut fixture = Fixture::new()?;
    let node = fixture.place(Kind::Constant)?;
    let graph = fixture.main;
    let kind = Kind::Literal(DataType::Boolean);
    let refused = Refactor::Replace { graph, node, kind };
    assert!(fixture.authoring.plan(&refused).is_err());
    // Gameplay that each project declares has nothing that stands for it.
    for kind in Kind::ALL {
        let old = !Kind::OFFERED.contains(&kind);
        assert!(old || replacements(kind).is_empty());
    }
    Ok(())
}
