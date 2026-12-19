//! Functions the games of other players can ask for, and asking for them.

use crate::engine::catalog;
use crate::support::{Fixture, Made, Outcome, port};
use visual::authoring::{Code, Refactor};
use visual::graph::{Audience, Kind, Literal, Pin, SymbolId};
use visual::semantic::{Caller, PEER, Purity, Remote, SENT, Transfer};

/// A class of the engine's `Node` with one function that takes a number.
fn fixture() -> Made<(Fixture, SymbolId, SymbolId)> {
    let mut fixture = Fixture::new()?;
    let engine = catalog().ok_or("the engine is not well formed")?;
    let offer = engine.offer_class("Node").ok_or("no Node")?;
    let base = Some(fixture.declare(&Refactor::Take(Box::new(offer)))?);
    let class = fixture.declare(&Refactor::CreateClass)?;
    fixture.plan_commit(&Refactor::Reparent { class, base })?;
    let asked = method(&mut fixture, class)?;
    Ok((fixture, class, asked))
}

fn method(fixture: &mut Fixture, class: SymbolId) -> Made<SymbolId> {
    let id = fixture.declare(&Refactor::CreateFunction)?;
    let owner = Some(class);
    fixture.plan_commit(&Refactor::SetOwner { id, owner })?;
    fixture.plan_commit(&Refactor::SetSignature {
        id,
        inputs: Vec::from([port(None, "value", Literal::Integer(0))]),
        outputs: Vec::new(),
    })?;
    Ok(id)
}

fn remote(id: SymbolId, remote: Remote) -> Refactor {
    let remote = Some(remote);
    Refactor::SetRemote { id, remote }
}

fn unsuited(fixture: &Fixture) -> bool {
    let found = fixture.authoring.diagnostics();
    found.iter().any(|held| held.code == Code::UnsuitedRemote)
}

#[test]
fn what_is_said_of_a_remote_function_is_kept_and_asked_by_name() -> Outcome {
    let (mut fixture, class, asked) = fixture()?;
    let ask = |to| Kind::Send(to, asked);
    let contract = |fixture: &Fixture, to| {
        let symbols = fixture.authoring.symbols();
        symbols.contract(ask(to), |_| None).is_some()
    };
    // What nobody else can ask for has no such node.
    assert!(!contract(&fixture, Audience::Everyone));

    let check = method(&mut fixture, class)?;
    fixture.plan_commit(&Refactor::SetSignature {
        id: check,
        inputs: Vec::from([port(None, "value", Literal::Integer(0))]),
        outputs: Vec::from([port(None, "may", Literal::Boolean(false))]),
    })?;
    let purity = Purity::Pure;
    fixture.plan_commit(&Refactor::SetPurity { id: check, purity })?;
    let held = Remote {
        caller: Caller::Anyone,
        local: true,
        transfer: Transfer::Ordered,
        channel: 3,
        check: Some(check),
    };
    fixture.plan_commit(&remote(asked, held))?;
    assert!(!unsuited(&fixture));
    for to in Audience::ALL {
        let node = fixture.place(ask(to))?;
        let session = fixture.authoring.session(fixture.main).ok_or("no body")?;
        let node = session.graph().node(node).ok_or("no node")?;
        let takes = |pin: Pin| node.inputs().iter().any(|spec| spec.pin == pin);
        assert!(node.outputs().iter().any(|spec| spec.pin == SENT));
        assert_eq!(takes(PEER), to == Audience::One);
        assert!(takes(Pin::Target));
    }
    assert_eq!(fixture.reopened()?, fixture.snapshot()?);

    // Without the check it would let everybody in: that is said, and the rest
    // of what was decided stays.
    fixture.plan_commit(&Refactor::DeleteFunction(check))?;
    let symbols = fixture.authoring.symbols();
    let now = symbols.function(asked).and_then(|held| held.remote);
    assert_eq!(
        now,
        Some(Remote {
            check: None,
            ..held
        })
    );
    fixture.undo()?;

    // No longer remote: what asked for it stays and is said to be wrong.
    let nodes = fixture.nodes();
    fixture.plan_commit(&Refactor::SetRemote {
        id: asked,
        remote: None,
    })?;
    assert!(!contract(&fixture, Audience::One));
    assert_eq!(fixture.nodes(), nodes);
    assert!(unsuited(&fixture));
    fixture.undo()?;
    assert!(!unsuited(&fixture));
    Ok(())
}

#[test]
fn asking_everyone_for_what_also_runs_here_is_a_call() -> Outcome {
    let (mut fixture, _, asked) = fixture()?;
    let local = |local| Remote {
        local,
        ..Remote::default()
    };
    fixture.plan_commit(&remote(asked, local(true)))?;
    let symbols = fixture.authoring.symbols();
    let body = symbols.function(asked).ok_or("no function")?.graph;
    fixture.place_in(body, Kind::Send(Audience::Everyone, asked), 0)?;
    let endless = |fixture: &Fixture| {
        let found = fixture.authoring.diagnostics();
        found.iter().any(|held| held.code == Code::RecursiveCall)
    };
    assert!(endless(&fixture));
    // Two games that answer each other take turns, and neither waits.
    fixture.plan_commit(&remote(asked, local(false)))?;
    assert!(!endless(&fixture));
    Ok(())
}

#[test]
fn a_function_that_cannot_be_asked_for_is_said() -> Outcome {
    let (mut fixture, class, asked) = fixture()?;
    fixture.plan_commit(&remote(asked, Remote::default()))?;
    assert!(!unsuited(&fixture));
    // An object of this game is nothing in another one.
    fixture.plan_commit(&Refactor::SetSignature {
        id: asked,
        inputs: Vec::from([port(None, "who", Literal::Null(class))]),
        outputs: Vec::new(),
    })?;
    assert!(unsuited(&fixture));
    fixture.undo()?;
    assert!(!unsuited(&fixture));
    // Nobody would hear an answer.
    fixture.plan_commit(&Refactor::SetSignature {
        id: asked,
        inputs: Vec::new(),
        outputs: Vec::from([port(None, "answer", Literal::Integer(0))]),
    })?;
    assert!(unsuited(&fixture));
    fixture.undo()?;
    // A class that is in no scene has no place both games agree on.
    let engine = catalog().ok_or("the engine is not well formed")?;
    let offer = engine.offer_class("RefCounted").ok_or("no class")?;
    let base = Some(fixture.declare(&Refactor::Take(Box::new(offer)))?);
    fixture.plan_commit(&Refactor::Reparent { class, base })?;
    assert!(unsuited(&fixture));
    Ok(())
}
