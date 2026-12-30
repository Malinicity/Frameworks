//! A weak reference is read where an object is asked for and takes what an
//! object gives. Weakness is how a reference is held, not what it refers to.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::Refactor;
use visual::document::{FormatError, Problem, decode, encode};
use visual::graph::{DataType, Element, Kind, NodeId, Pin, Refer, SymbolId};
use visual::semantic::Scope;

/// `derived` inherits from `base`; `other` is alone.
struct Classes {
    fixture: Fixture,
    base: SymbolId,
    derived: SymbolId,
    other: SymbolId,
}

fn classes() -> Made<Classes> {
    let mut fixture = Fixture::new()?;
    let mut class = || fixture.declare(&Refactor::CreateClass);
    let (base, derived, other) = (class()?, class()?, class()?);
    fixture.plan_commit(&Refactor::Reparent {
        class: derived,
        base: Some(base),
    })?;
    Ok(Classes {
        fixture,
        base,
        derived,
        other,
    })
}

impl Classes {
    fn get(&mut self, ty: DataType) -> Made<NodeId> {
        let id = self.fixture.declare(&Refactor::CreateVariable {
            scope: Scope::Member,
            ty,
        })?;
        self.fixture.place(Kind::Get(id))
    }

    fn connects(&mut self, from: DataType, to: DataType) -> Made<bool> {
        let read = self.get(from)?;
        let id = self.fixture.declare(&Refactor::CreateVariable {
            scope: Scope::Member,
            ty: to,
        })?;
        let write = self.fixture.place(Kind::Set(id))?;
        let made = self
            .fixture
            .connect((read, Pin::Value), (write, Pin::Value));
        Ok(made.is_ok())
    }
}

#[test]
fn a_weak_reference_satisfies_the_object_it_names() -> Outcome {
    let mut c = classes()?;
    let (base, derived) = (c.base, c.derived);
    assert!(c.connects(DataType::Weak(base), DataType::Object(base))?);
    assert!(c.connects(DataType::Weak(derived), DataType::Object(base))?);
    Ok(())
}

#[test]
fn a_weak_reference_takes_an_object_and_another_weak_reference() -> Outcome {
    let mut c = classes()?;
    let (base, derived) = (c.base, c.derived);
    assert!(c.connects(DataType::Object(base), DataType::Weak(base))?);
    assert!(c.connects(DataType::Object(derived), DataType::Weak(base))?);
    assert!(c.connects(DataType::Weak(derived), DataType::Weak(base))?);
    Ok(())
}

#[test]
fn weakness_does_not_relate_classes_that_are_not() -> Outcome {
    let mut c = classes()?;
    let (base, derived, other) = (c.base, c.derived, c.other);
    assert!(!c.connects(DataType::Weak(base), DataType::Object(derived))?);
    assert!(!c.connects(DataType::Object(base), DataType::Weak(derived))?);
    assert!(!c.connects(DataType::Weak(other), DataType::Object(base))?);
    let weak = DataType::List(Element::Weak(base));
    assert!(!c.connects(weak, DataType::List(Element::Object(base)))?);
    Ok(())
}

#[test]
fn a_weak_reference_is_asked_whether_it_is_valid() -> Outcome {
    let mut c = classes()?;
    let base = c.base;
    let read = c.get(DataType::Weak(base))?;
    let valid = c.fixture.place(Kind::Refer(Refer::Valid(base)))?;
    c.fixture.connect((read, Pin::Value), (valid, Pin::Value))?;
    Ok(())
}

#[test]
fn a_weak_wire_is_written_under_the_schema_that_admits_it() -> Outcome {
    let mut c = classes()?;
    let base = c.base;
    assert!(c.connects(DataType::Weak(base), DataType::Object(base))?);
    let document = c.fixture.snapshot()?;
    let written = encode(&document).map_err(|error| error.problem.message())?;
    assert!(written.starts_with("frameworks-document 22\n"), "{written}");
    let reopened = decode(&written).map_err(|error| error.problem.message())?;
    assert_eq!(reopened, document);
    let older = written.replacen("frameworks-document 22", "frameworks-document 21", 1);
    let refused = decode(&older).err();
    let problem = refused.map(|error: FormatError| error.problem);
    assert!(matches!(problem, Some(Problem::Broken(..))), "{problem:?}");
    Ok(())
}
