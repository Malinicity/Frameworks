//! A reference to a class is accepted where a reference to one of its bases
//! is expected, and nowhere else.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::Refactor;
use visual::document::DocumentId;
use visual::graph::{
    DataType, Element, Fragment, GraphError, Kind, NodeId, Pin, Position, SymbolId,
};
use visual::semantic::Scope;

/// `leaf` inherits from `derived`, which inherits from `base`; `other` is alone.
struct Classes {
    fixture: Fixture,
    base: SymbolId,
    derived: SymbolId,
    leaf: SymbolId,
    other: SymbolId,
}

fn classes() -> Made<Classes> {
    let mut fixture = Fixture::new()?;
    let mut class = || fixture.declare(&Refactor::CreateClass);
    let (base, derived, leaf, other) = (class()?, class()?, class()?, class()?);
    for (class, parent) in [(derived, base), (leaf, derived)] {
        fixture.plan_commit(&Refactor::Reparent {
            class,
            base: Some(parent),
        })?;
    }
    Ok(Classes {
        fixture,
        base,
        derived,
        leaf,
        other,
    })
}

impl Classes {
    fn variable(&mut self, ty: DataType) -> Made<SymbolId> {
        self.fixture.declare(&Refactor::CreateVariable {
            scope: Scope::Member,
            ty,
        })
    }

    /// A read of a variable of type `from` and a write of one of type `to`.
    fn ends(&mut self, from: DataType, to: DataType) -> Made<(NodeId, NodeId)> {
        let (source, target) = (self.variable(from)?, self.variable(to)?);
        let read = self.fixture.place(Kind::Get(source))?;
        let write = self.fixture.place(Kind::Set(target))?;
        Ok((read, write))
    }

    fn connects(&mut self, from: DataType, to: DataType) -> Made<bool> {
        let (read, write) = self.ends(from, to)?;
        let before = self.fixture.links();
        let made = self
            .fixture
            .connect((read, Pin::Value), (write, Pin::Value));
        assert_eq!(made.is_ok(), self.fixture.links() == before + 1);
        Ok(made.is_ok())
    }
}

#[test]
fn a_derived_reference_satisfies_its_direct_base() -> Outcome {
    let mut c = classes()?;
    assert!(c.connects(DataType::Object(c.derived), DataType::Object(c.base))?);
    Ok(())
}

#[test]
fn a_derived_reference_satisfies_a_base_further_up() -> Outcome {
    let mut c = classes()?;
    assert!(c.connects(DataType::Object(c.leaf), DataType::Object(c.base))?);
    Ok(())
}

#[test]
fn a_base_reference_does_not_satisfy_a_derived_one() -> Outcome {
    let mut c = classes()?;
    assert!(!c.connects(DataType::Object(c.base), DataType::Object(c.derived))?);
    assert!(!c.connects(DataType::Object(c.other), DataType::Object(c.base))?);
    assert!(c.connects(DataType::Object(c.base), DataType::Object(c.base))?);
    Ok(())
}

#[test]
fn collections_of_references_are_invariant() -> Outcome {
    let mut c = classes()?;
    let list = |id| DataType::List(Element::Object(id));
    assert!(!c.connects(list(c.derived), list(c.base))?);
    assert!(c.connects(list(c.base), list(c.base))?);
    Ok(())
}

#[test]
fn structurally_equal_declarations_stay_different_types() -> Outcome {
    let mut c = classes()?;
    let one = c.fixture.declare(&Refactor::CreateStructure)?;
    let two = c.fixture.declare(&Refactor::CreateStructure)?;
    assert!(!c.connects(DataType::Struct(one), DataType::Struct(two))?);
    Ok(())
}

#[test]
fn an_imported_class_is_related_to_a_local_one_only_as_its_declared_base() -> Outcome {
    let mut c = classes()?;
    // The imported identity has the same number as the local base.
    let imported = c.fixture.declare(&Refactor::Import {
        document: DocumentId::new(99),
        symbol: c.base,
        name: "Elsewhere".into(),
    })?;
    assert!(!c.connects(DataType::Object(imported), DataType::Object(c.base))?);
    assert!(!c.connects(DataType::Object(c.other), DataType::Object(imported))?);
    c.fixture.plan_commit(&Refactor::Reparent {
        class: c.other,
        base: Some(imported),
    })?;
    assert!(c.connects(DataType::Object(c.other), DataType::Object(imported))?);
    assert!(!c.connects(DataType::Object(imported), DataType::Object(c.other))?);
    assert!(!c.connects(DataType::Object(c.other), DataType::Object(c.base))?);
    Ok(())
}

#[test]
fn a_type_that_is_no_longer_declared_admits_no_new_connection() -> Outcome {
    let mut c = classes()?;
    let gone = c.other;
    let (read, write) = c.ends(DataType::Object(gone), DataType::Object(gone))?;
    c.fixture.plan_commit(&Refactor::Delete(gone))?;
    let made = c.fixture.connect((read, Pin::Value), (write, Pin::Value));
    assert_eq!(
        made.err().map(|error| error.to_string()),
        Some(GraphError::Unresolved.message().to_string())
    );
    Ok(())
}

#[test]
fn changing_the_base_states_the_connections_it_removes() -> Outcome {
    let mut c = classes()?;
    assert!(c.connects(DataType::Object(c.derived), DataType::Object(c.base))?);
    let before = c.fixture.snapshot()?;
    let detach = Refactor::Reparent {
        class: c.derived,
        base: None,
    };
    let plan = c.fixture.plan(&detach)?;
    assert_eq!(plan.impact().links, 1);
    assert!(plan.impact().is_destructive());
    // Not committing is cancelling.
    assert_eq!(c.fixture.snapshot()?, before);
    c.fixture.commit(plan)?;
    assert_eq!(c.fixture.links(), 0);
    c.fixture.undo()?;
    assert_eq!(c.fixture.links(), 1);
    c.fixture.redo()?;
    assert_eq!(c.fixture.links(), 0);
    Ok(())
}

#[test]
fn a_connection_to_a_base_survives_writing_and_reading() -> Outcome {
    let mut c = classes()?;
    assert!(c.connects(DataType::Object(c.leaf), DataType::Object(c.base))?);
    let data = c.fixture.reopened()?;
    assert_eq!(data, c.fixture.snapshot()?);
    let restored = visual::authoring::Authoring::restore(&data);
    assert!(restored.is_ok());
    Ok(())
}

#[test]
fn a_pasted_connection_to_a_base_is_admitted() -> Outcome {
    let mut c = classes()?;
    assert!(c.connects(DataType::Object(c.derived), DataType::Object(c.base))?);
    let main = c.fixture.main;
    let session = c.fixture.authoring.session(main).ok_or("no graph")?;
    let ids: Vec<_> = session.graph().nodes().map(|node| node.id()).collect();
    let fragment = Fragment::capture(session.graph(), &ids).map_err(GraphError::message)?;
    let pasted =
        c.fixture
            .authoring
            .paste(main, DocumentId::new(7), &fragment, Position::new(400, 0));
    assert!(pasted.is_ok(), "{pasted:?}");
    assert_eq!(c.fixture.links(), 2);
    Ok(())
}
