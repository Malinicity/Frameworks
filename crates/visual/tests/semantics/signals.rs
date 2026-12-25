//! A signal is admitted only as the engine can have it: named in snake case,
//! carrying values the engine has a form for, and owned by a class.

use crate::support::{Fixture, Made, Outcome, field};
use visual::authoring::{Refactor, StructureError};
use visual::graph::{DataType, Element, Key, Literal, SymbolId};
use visual::semantic::{SymbolError, carried};

fn refused(error: SymbolError) -> Option<StructureError> {
    Some(StructureError::Symbol(error))
}

/// A signal of a class.
fn signal(fixture: &mut Fixture) -> Made<SymbolId> {
    let class = fixture.declare(&Refactor::CreateClass)?;
    fixture.declare(&Refactor::CreateSignal { owner: Some(class) })
}

/// A structure, weak references and collections that hold them.
fn not_carried(fixture: &mut Fixture) -> Made<Vec<DataType>> {
    let class = fixture.declare(&Refactor::CreateClass)?;
    let of = fixture.declare(&Refactor::CreateStructure)?;
    let record = DataType::Struct(of);
    let weak = DataType::Weak(class);
    let held = Element::of(record).ok_or("too deep")?;
    let loose = Element::of(weak).ok_or("too deep")?;
    let row = Element::of(DataType::List(held)).ok_or("too deep")?;
    Ok(Vec::from([
        record,
        weak,
        DataType::List(held),
        DataType::Map(Key::Text, loose),
        DataType::Map(Key::Integer, row),
    ]))
}

#[test]
fn a_parameter_the_engine_cannot_carry_is_refused() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = signal(&mut fixture)?;
    for ty in not_carried(&mut fixture)? {
        assert!(!carried(ty));
        let parameters = Vec::from([field("given", Literal::default_of(ty))]);
        let change = Refactor::SetParameters { id, parameters };
        let found = fixture.authoring.plan(&change).err();
        assert_eq!(found, refused(SymbolError::SignalParameter), "{ty:?}");
    }
    let list = DataType::List(Element::Integer);
    for ty in [list, DataType::Set(Key::Text), DataType::Float] {
        assert!(carried(ty));
        let parameters = Vec::from([field("given", Literal::default_of(ty))]);
        fixture.plan_commit(&Refactor::SetParameters { id, parameters })?;
    }
    Ok(())
}

#[test]
fn a_signal_is_renamed_in_snake_case_only() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = signal(&mut fixture)?;
    for name in ["Hit", "onHit", "a__b", "__", "golpeó"] {
        let change = Refactor::Rename {
            id,
            name: name.into(),
        };
        let found = fixture.authoring.plan(&change).err();
        assert_eq!(found, refused(SymbolError::SignalName), "{name}");
    }
    for name in ["hit_2", "_private", "type_"] {
        fixture.rename(id, name)?;
    }
    Ok(())
}

#[test]
fn a_signal_is_not_taken_from_its_class() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = signal(&mut fixture)?;
    let change = Refactor::SetOwner { id, owner: None };
    let found = fixture.authoring.plan(&change).err();
    assert_eq!(found, refused(SymbolError::SignalOwner));
    Ok(())
}
