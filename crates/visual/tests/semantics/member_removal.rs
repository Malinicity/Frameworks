//! Taking away a member of the engine that a document holds.

use crate::engine::{catalog, offered};
use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Refactor, Usage, Use};
use visual::catalog::Offer;
use visual::graph::Position;

fn slide() -> Made<Offer> {
    let known = catalog().ok_or("the engine is not well formed")?;
    offered(&known, "CharacterBody2D", "move_and_slide")
}

#[test]
fn a_member_nothing_uses_is_removed_and_one_in_use_is_asked_about() -> Outcome {
    let mut fixture = Fixture::new()?;
    let member = fixture.declare(&Refactor::Take(Box::new(slide()?)))?;
    let delete = Refactor::Delete(member);
    let plan = fixture.authoring.plan(&delete);
    assert!(!plan.map_err(|e| e.message())?.impact().is_destructive());
    fixture.plan_commit(&delete)?;
    assert!(fixture.authoring.symbols().native_member(member).is_none());
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);

    let wanted = Use {
        offer: slide()?,
        usage: Usage::Call,
        graph: fixture.main,
        position: Position::new(0, 0),
        wire: None,
    };
    let placed = fixture.plan_commit(&Refactor::Use(Box::new(wanted)))?;
    let delete = Refactor::Delete(placed.symbol.ok_or("nothing was taken")?);
    let plan = fixture.authoring.plan(&delete);
    assert_eq!(plan.map_err(|e| e.message())?.impact().nodes, 1);
    fixture.plan_commit(&delete)?;
    assert_eq!(fixture.nodes(), 0);
    Ok(())
}
