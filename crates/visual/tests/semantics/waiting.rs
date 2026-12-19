//! Functions that may take more than a frame: who declares them, who calls
//! them and what they cannot be besides.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Code, Refactor};
use visual::document::GraphId;
use visual::graph::{GraphError, Kind, Pin, SymbolId};
use visual::semantic::{Dispatch, Purity, Receiver};

/// A class, a function of it that waits and another that does not.
fn class() -> Made<(Fixture, SymbolId, [SymbolId; 2])> {
    let mut fixture = Fixture::new()?;
    let class = fixture.declare(&Refactor::CreateClass)?;
    let mut own = || -> Made<SymbolId> {
        let id = fixture.declare(&Refactor::CreateFunction)?;
        let owner = Some(class);
        fixture.plan_commit(&Refactor::SetOwner { id, owner })?;
        Ok(id)
    };
    let held = [own()?, own()?];
    let [id, _] = held;
    let purity = Purity::Waits;
    fixture.plan_commit(&Refactor::SetPurity { id, purity })?;
    Ok((fixture, class, held))
}

fn graph(fixture: &Fixture, id: SymbolId) -> Made<GraphId> {
    let held = fixture.authoring.symbols().function(id);
    Ok(held.ok_or("no function")?.graph)
}

fn codes(fixture: &Fixture) -> Vec<Code> {
    let found = fixture.authoring.diagnostics();
    found.iter().map(|held| held.code).collect()
}

#[test]
fn it_says_so_keeps_what_it_takes_and_survives_the_file() -> Outcome {
    let (mut fixture, _, [id, _]) = class()?;
    let inside = graph(&fixture, id)?;
    fixture.place_in(inside, Kind::Delay, 300)?;
    let call = fixture.place_in(inside, Kind::Call(id), 600)?;
    let session = fixture.authoring.session(inside).ok_or("no body")?;
    let node = session.graph().node(call).ok_or("no call")?;
    assert!(node.title().starts_with("Wait for "), "{}", node.title());
    assert!(node.inputs().iter().all(|spec| spec.pin != Pin::Target));
    assert!(codes(&fixture).contains(&Code::RecursiveMacro));
    assert!(!codes(&fixture).contains(&Code::SuspendingFunction));
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);
    Ok(())
}

#[test]
fn only_what_may_wait_calls_it_and_only_for_itself() -> Outcome {
    let (mut fixture, _, [id, plain]) = class()?;
    let main = fixture.main;
    let refused = fixture.place_in(main, Kind::Call(id), 0);
    let refused = refused.err().ok_or("another object waited for it")?;
    assert_eq!(refused.to_string(), {
        let said: Box<dyn std::error::Error> = GraphError::OutOfScope.message().into();
        said.to_string()
    });
    let body = graph(&fixture, plain)?;
    let reference = fixture.place_in(body, Kind::Reference(id), 0);
    assert!(reference.is_err(), "it is no value");
    fixture.place_in(body, Kind::Call(id), 300)?;
    assert!(codes(&fixture).contains(&Code::SuspendingFunction));
    Ok(())
}

#[test]
fn what_only_an_instance_can_do_is_given_up_with_it() -> Outcome {
    let (mut fixture, _, [id, plain]) = class()?;
    let purity = |fixture: &Fixture| {
        let held = fixture.authoring.symbols().function(id);
        held.map(|held| held.purity)
    };
    let receiver = Receiver::Static;
    fixture.plan_commit(&Refactor::SetReceiver { id, receiver })?;
    assert_eq!(purity(&fixture), Some(Purity::Impure));
    fixture.undo()?;
    let dispatch = Dispatch::Scripts;
    fixture.plan_commit(&Refactor::SetDispatch { id, dispatch })?;
    assert_eq!(purity(&fixture), Some(Purity::Impure));
    fixture.undo()?;
    fixture.plan_commit(&Refactor::SetOwner { id, owner: None })?;
    assert_eq!(purity(&fixture), Some(Purity::Impure));
    let purity = Purity::Waits;
    let free = Refactor::SetPurity { id, purity };
    assert!(fixture.authoring.plan(&free).is_err(), "it has no object");
    let own = Refactor::SetPurity { id: plain, purity };
    assert!(fixture.authoring.plan(&own).is_ok());
    Ok(())
}
