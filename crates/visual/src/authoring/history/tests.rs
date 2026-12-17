use super::*;
use crate::authoring::{Refactor, StructureError};
use crate::document::DocumentId;
use crate::graph::{DataType, Kind, Position, SymbolId};
use crate::semantic::Scope;

/// A variable read from two graphs, and a rename of it as the newest step.
fn renamed() -> Result<Authoring, StructureError> {
    let mut authoring = Authoring::new(DocumentId::new(1), [])?;
    let first = authoring.create_graph("First")?;
    let second = authoring.create_graph("Second")?;
    let commit = |authoring: &mut Authoring, refactor: &Refactor| {
        let plan = authoring.plan(refactor)?;
        authoring.commit(plan)
    };
    let scope = Scope::Member;
    let ty = DataType::Integer;
    commit(&mut authoring, &Refactor::CreateVariable { scope, ty })?;
    let id = SymbolId::new(0);
    for graph in [first, second] {
        authoring.place(graph, Kind::Get(id), Position::new(0, 0))?;
    }
    let name = String::from("score");
    commit(&mut authoring, &Refactor::RenameVariable { id, name })?;
    Ok(authoring)
}

fn revisions_of(authoring: &Authoring) -> Vec<u64> {
    let slots = authoring.slots.iter();
    slots.map(|slot| slot.session.revision().number()).collect()
}

#[test]
fn a_composite_step_that_cannot_finish_does_not_start() -> Result<(), StructureError> {
    for backwards in [true, false] {
        let mut authoring = renamed()?;
        if !backwards {
            authoring.undo()?;
        }
        if let Some(last) = authoring.slots.last_mut() {
            last.session.exhaust_revisions();
        }
        let version = authoring.version();
        let snapshot = authoring.snapshot()?;
        let revisions = revisions_of(&authoring);
        let position = (authoring.cursor, authoring.history.len(), authoring.stamp);
        let refused = if backwards {
            authoring.undo()
        } else {
            authoring.redo()
        };
        assert_eq!(refused, Err(GraphError::Exhausted));
        assert_eq!(authoring.version(), version);
        assert_eq!(authoring.snapshot()?, snapshot);
        assert_eq!(revisions_of(&authoring), revisions);
        assert_eq!(
            (authoring.cursor, authoring.history.len(), authoring.stamp),
            position
        );
    }
    Ok(())
}

#[test]
fn a_commit_that_cannot_refresh_every_graph_is_refused_whole() -> Result<(), StructureError> {
    let mut authoring = renamed()?;
    if let Some(last) = authoring.slots.last_mut() {
        last.session.exhaust_revisions();
    }
    let snapshot = authoring.snapshot()?;
    let revisions = revisions_of(&authoring);
    let id = SymbolId::new(0);
    let plan = authoring.plan(&Refactor::DeleteVariable(id))?;
    assert_eq!(
        authoring.commit(plan).err(),
        Some(StructureError::Graph(GraphError::Exhausted))
    );
    assert_eq!(authoring.snapshot()?, snapshot);
    assert_eq!(revisions_of(&authoring), revisions);
    Ok(())
}
