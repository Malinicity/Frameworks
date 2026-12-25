//! Differences between versions of a document and their three-way merge.

use crate::support::{Fixture, Made, Outcome, field};
use visual::authoring::Refactor;
use visual::document::{DocumentData, Edited, MergeError, Proposal, Reason, Side, Subject};
use visual::document::{differences, encode};
use visual::graph::{DataType, Kind, Literal, NodeId, Position, SymbolId};
use visual::semantic::{ContentError, Held, Scope, StateTree, TreeLink, TreeState, TreeTask};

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

pub fn version(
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

pub fn proposal(
    base: &DocumentData,
    local: &DocumentData,
    external: &DocumentData,
) -> Made<Proposal> {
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

/// Two trees and a query that nothing names yet.
struct Behaviour {
    base: DocumentData,
    first: SymbolId,
    second: SymbolId,
    query: SymbolId,
}

fn tree_of(data: &DocumentData, id: SymbolId) -> Made<StateTree> {
    let held = data.symbols.content(id).and_then(|held| held.state_tree());
    Ok(held.ok_or("no tree")?.clone())
}

fn kept(fixture: &mut Fixture, id: SymbolId, what: Held) -> Outcome {
    let what = Box::new(what);
    fixture.plan_commit(&Refactor::SetContent { id, what })?;
    Ok(())
}

/// Change the tree `id` of the version the fixture holds.
fn grown(
    fixture: &mut Fixture,
    id: SymbolId,
    change: impl FnOnce(&mut StateTree) -> Outcome,
) -> Outcome {
    let mut tree = tree_of(&fixture.snapshot()?, id)?;
    change(&mut tree)?;
    kept(fixture, id, Held::StateTree(tree))
}

fn behaviour() -> Made<Behaviour> {
    let mut fixture = Fixture::new()?;
    let first = fixture.declare(&Refactor::CreateStateTree)?;
    let second = fixture.declare(&Refactor::CreateStateTree)?;
    let query = fixture.declare(&Refactor::CreateQuery)?;
    grown(&mut fixture, first, |tree| {
        for _ in 0..3 {
            tree.add_child(0).ok_or("no child")?;
        }
        Ok(())
    })?;
    Ok(Behaviour {
        base: fixture.snapshot()?,
        first,
        second,
        query,
    })
}

fn states(data: &DocumentData, id: SymbolId) -> Made<Vec<u32>> {
    let tree = tree_of(data, id)?;
    Ok(tree.states.iter().map(|state| state.id).collect())
}

/// One conflict on `subject`, and each side of it as that side left it.
fn disputed(
    base: &DocumentData,
    local: &DocumentData,
    external: &DocumentData,
    id: SymbolId,
) -> Outcome {
    let proposal = proposal(base, local, external)?;
    let [conflict] = proposal.conflicts() else {
        return Err("expected one conflict".into());
    };
    assert_eq!(conflict.subject, Subject::Declaration(id));
    assert_eq!(conflict.reason, Reason::BothChanged);
    assert_eq!(proposal.resolve(&[]), Err(MergeError::Undecided));
    for (side, held) in [(Side::Local, local), (Side::External, external)] {
        let merged = proposal.resolve(&[side]).map_err(MergeError::message)?;
        assert_eq!(merged.symbols.content(id), held.symbols.content(id));
    }
    Ok(())
}

#[test]
fn edits_to_different_trees_merge_without_a_decision() -> Outcome {
    let start = behaviour()?;
    let local = version(&start.base, |f| {
        grown(f, start.first, |tree| {
            tree.shift(2, true).ok_or("no sibling")?;
            Ok(())
        })
    })?;
    let external = version(&start.base, |f| {
        grown(f, start.second, |tree| {
            tree.add_child(0).ok_or("no child")?;
            Ok(())
        })
    })?;
    let proposal = proposal(&start.base, &local, &external)?;
    assert!(proposal.conflicts().is_empty());
    let merged = proposal.resolve(&[]).map_err(MergeError::message)?;
    assert_eq!(states(&merged, start.first)?, states(&local, start.first)?);
    let second = states(&external, start.second)?;
    assert_eq!(states(&merged, start.second)?, second);
    encode(&merged).map_err(|error| error.problem.message())?;
    Ok(())
}

#[test]
fn two_orders_of_one_tree_are_a_conflict() -> Outcome {
    let start = behaviour()?;
    let shifted = |at: usize| {
        version(&start.base, |f| {
            grown(f, start.first, |tree| {
                tree.shift(at, true).ok_or("no sibling")?;
                Ok(())
            })
        })
    };
    disputed(&start.base, &shifted(2)?, &shifted(3)?, start.first)
}

#[test]
fn two_edits_of_one_query_are_a_conflict() -> Outcome {
    let start = behaviour()?;
    let added = |word: &str| {
        version(&start.base, |f| {
            let held = f.snapshot()?;
            let held = held.symbols.content(start.query);
            let mut query = held
                .and_then(|held| held.query())
                .ok_or("no query")?
                .clone();
            query.add_test(word).map_err(ContentError::message)?;
            kept(f, start.query, Held::Query(query))
        })
    };
    disputed(
        &start.base,
        &added("visible")?,
        &added("path")?,
        start.query,
    )
}

/// Deleting `gone` on one side while `using` starts to name it on the other is
/// asked about, whichever side did which.
fn deletion_is_asked(start: &Behaviour, gone: SymbolId, using: impl Fn(&mut TreeState)) -> Outcome {
    let deleted = version(&start.base, |f| {
        f.plan_commit(&Refactor::Delete(gone))?;
        Ok(())
    })?;
    let used = version(&start.base, |f| {
        grown(f, start.first, |tree| {
            using(tree.states.get_mut(1).ok_or("no state")?);
            Ok(())
        })
    })?;
    for (local, external, kept) in [
        (&deleted, &used, Side::External),
        (&used, &deleted, Side::Local),
    ] {
        let proposal = proposal(&start.base, local, external)?;
        let [conflict] = proposal.conflicts() else {
            return Err("expected the deletion to be asked about".into());
        };
        assert_eq!(conflict.subject, Subject::Declaration(gone));
        assert_eq!(conflict.reason, Reason::DeletedAndUsed);
        // Keeping the side that uses it keeps what it uses.
        let merged = proposal.resolve(&[kept]).map_err(MergeError::message)?;
        let found = merged.symbols.content(gone);
        assert_eq!(found, start.base.symbols.content(gone));
    }
    Ok(())
}

#[test]
fn deleting_a_query_a_tree_started_to_run_is_asked_about() -> Outcome {
    let start = behaviour()?;
    deletion_is_asked(&start, start.query, |state| {
        state.tasks.push(TreeTask::Query(Some(start.query), None));
    })
}

#[test]
fn deleting_a_tree_another_tree_started_to_run_is_asked_about() -> Outcome {
    let start = behaviour()?;
    deletion_is_asked(&start, start.second, |state| {
        state.runs = Some(TreeLink::new(start.second));
    })
}
