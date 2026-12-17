//! Differences between versions of a document and their three-way merge.

use crate::support::{Fixture, Made, Outcome, field};
use visual::authoring::Refactor;
use visual::document::{DocumentData, Edited, MergeError, Proposal, Reason, Side, Subject};
use visual::document::{differences, encode};
use visual::graph::{DataType, Kind, Literal, NodeId, Position, SymbolId};
use visual::semantic::Scope;

/// A document with one variable, one function and one node.
struct Start {
    fixture: Fixture,
    base: DocumentData,
    variable: SymbolId,
    function: SymbolId,
    node: NodeId,
}

fn start() -> Made<Start> {
    let mut fixture = Fixture::new()?;
    let variable = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Integer,
    })?;
    let function = fixture.declare(&Refactor::CreateFunction)?;
    let node = fixture.place(Kind::Print)?;
    Ok(Start {
        base: fixture.snapshot()?,
        fixture,
        variable,
        function,
        node,
    })
}

fn version(
    data: &DocumentData,
    change: impl FnOnce(&mut Fixture) -> Outcome,
) -> Made<DocumentData> {
    let mut fixture = Fixture::new()?;
    let restored = visual::authoring::Authoring::restore(data);
    fixture.authoring = restored.map_err(|error| error.message())?;
    change(&mut fixture)?;
    fixture.snapshot()
}

fn moved(fixture: &mut Fixture, node: NodeId) -> Outcome {
    let session = fixture.authoring.session(fixture.main);
    let revision = session.ok_or("no graph")?.revision();
    let moves = Vec::from([(node, Position::new(640, 80))]);
    let result = fixture
        .authoring
        .edit(fixture.main)
        .move_nodes(revision, moves);
    result.map_err(visual::graph::GraphError::message)?;
    Ok(())
}

fn renamed(fixture: &mut Fixture, id: SymbolId, name: &str) -> Outcome {
    let name = name.into();
    fixture.plan_commit(&Refactor::RenameVariable { id, name })?;
    Ok(())
}

fn signed(fixture: &mut Fixture, id: SymbolId, parameter: &str) -> Outcome {
    fixture.plan_commit(&Refactor::SetSignature {
        id,
        inputs: Vec::from([field(parameter, Literal::Integer(0))]),
        outputs: Vec::new(),
    })?;
    Ok(())
}

fn proposal(base: &DocumentData, local: &DocumentData, external: &DocumentData) -> Made<Proposal> {
    let proposal = Proposal::new(base, local, external);
    Ok(proposal.map_err(MergeError::message)?)
}

#[test]
fn a_move_is_a_layout_difference_and_nothing_else() -> Outcome {
    let start = start()?;
    let after = version(&start.base, |f| moved(f, start.node))?;
    let found = differences(&start.base, &after);
    let [only] = found.as_slice() else {
        return Err("expected one difference".into());
    };
    assert!(matches!(only.subject, Subject::Layout(..)));
    assert_eq!(only.edited, Edited::Changed);
    Ok(())
}

#[test]
fn a_move_and_a_rename_merge_without_a_decision() -> Outcome {
    let start = start()?;
    let local = version(&start.base, |f| moved(f, start.node))?;
    let external = version(&start.base, |f| renamed(f, start.variable, "score"))?;
    let proposal = proposal(&start.base, &local, &external)?;
    assert!(proposal.conflicts().is_empty());
    let merged = proposal.resolve(&[]).map_err(MergeError::message)?;
    let name = merged.symbols.variable(start.variable).map(|v| &*v.name);
    assert_eq!(name, Some("score"));
    let graph = merged.graphs.first().ok_or("no graph")?;
    let position = graph.data.nodes.first().map(|node| node.position);
    assert_eq!(position, Some(Position::new(640, 80)));
    encode(&merged).map_err(|error| error.problem.message())?;
    Ok(())
}

#[test]
fn incompatible_signatures_conflict_and_need_a_decision() -> Outcome {
    let start = start()?;
    let local = version(&start.base, |f| signed(f, start.function, "amount"))?;
    let external = version(&start.base, |f| signed(f, start.function, "count"))?;
    let proposal = proposal(&start.base, &local, &external)?;
    let [conflict] = proposal.conflicts() else {
        return Err("expected one conflict".into());
    };
    assert_eq!(conflict.subject, Subject::Declaration(start.function));
    assert_eq!(conflict.reason, Reason::BothChanged);
    assert_eq!(proposal.resolve(&[]), Err(MergeError::Undecided));
    let merged = proposal
        .resolve(&[Side::External])
        .map_err(MergeError::message)?;
    let function = merged
        .symbols
        .function(start.function)
        .ok_or("no function")?;
    let name = function.inputs.first().map(|port| &*port.name);
    assert_eq!(name, Some("count"));
    Ok(())
}

#[test]
fn deleting_what_the_other_side_changed_is_a_conflict() -> Outcome {
    let start = start()?;
    let id = start.variable;
    let local = version(&start.base, |f| {
        f.plan_commit(&Refactor::DeleteVariable(id))?;
        Ok(())
    })?;
    let external = version(&start.base, |f| renamed(f, id, "kept"))?;
    let proposal = proposal(&start.base, &local, &external)?;
    let reasons: Vec<_> = proposal.conflicts().iter().map(|c| c.reason).collect();
    assert_eq!(reasons, [Reason::DeletedAndChanged]);
    let kept = proposal
        .resolve(&[Side::External])
        .map_err(MergeError::message)?;
    assert_eq!(kept.symbols.variable(id).map(|v| &*v.name), Some("kept"));
    Ok(())
}

#[test]
fn deleting_what_the_other_side_started_using_is_a_conflict() -> Outcome {
    let start = start()?;
    let id = start.variable;
    let local = version(&start.base, |f| {
        f.plan_commit(&Refactor::DeleteVariable(id))?;
        Ok(())
    })?;
    let external = version(&start.base, |f| {
        f.place(Kind::Get(id))?;
        Ok(())
    })?;
    let proposal = proposal(&start.base, &local, &external)?;
    let [conflict] = proposal.conflicts() else {
        return Err("expected one conflict".into());
    };
    assert_eq!(conflict.subject, Subject::Declaration(id));
    assert_eq!(conflict.reason, Reason::DeletedAndUsed);
    Ok(())
}

#[test]
fn independent_additions_with_the_same_numbers_both_survive() -> Outcome {
    let start = start()?;
    let add = |name: &'static str| {
        move |f: &mut Fixture| -> Outcome {
            let id = f.declare(&Refactor::CreateVariable {
                scope: Scope::Member,
                ty: DataType::Boolean,
            })?;
            renamed(f, id, name)?;
            f.place(Kind::Get(id))?;
            Ok(())
        }
    };
    let local = version(&start.base, add("mine"))?;
    let external = version(&start.base, add("theirs"))?;
    let proposal = proposal(&start.base, &local, &external)?;
    assert!(proposal.conflicts().is_empty());
    let merged = proposal.resolve(&[]).map_err(MergeError::message)?;
    assert_eq!(merged.symbols.variables.len(), 3);
    let graph = merged.graphs.first().ok_or("no graph")?;
    assert_eq!(graph.data.nodes.len(), 3);
    encode(&merged).map_err(|error| error.problem.message())?;
    Ok(())
}

#[test]
fn a_merge_is_one_step_that_undo_takes_back() -> Outcome {
    let mut start = start()?;
    let external = version(&start.base, |f| renamed(f, start.variable, "score"))?;
    let local = start.fixture.snapshot()?;
    let proposal = proposal(&start.base, &local, &external)?;
    let merged = proposal.resolve(&[]).map_err(MergeError::message)?;
    let adopt = Refactor::Adopt(Box::new(merged.clone()));
    // Planning is the preview; cancelling it leaves the document as it was.
    drop(start.fixture.plan(&adopt)?);
    assert_eq!(start.fixture.snapshot()?, local);
    let saved = start.fixture.authoring.version();
    start.fixture.plan_commit(&adopt)?;
    assert_eq!(start.fixture.snapshot()?.symbols, merged.symbols);
    assert!(!start.fixture.authoring.is_at(&saved));
    start.fixture.undo()?;
    assert_eq!(start.fixture.snapshot()?.symbols, local.symbols);
    start.fixture.redo()?;
    assert_eq!(start.fixture.snapshot()?.symbols, merged.symbols);
    Ok(())
}

#[test]
fn another_document_is_not_merged() -> Outcome {
    let start = start()?;
    let mut other = start.base.clone();
    other.id = visual::document::DocumentId::new(12345);
    let result = Proposal::new(&start.base, &start.base, &other);
    assert!(matches!(result, Err(MergeError::DifferentDocument)));
    Ok(())
}
