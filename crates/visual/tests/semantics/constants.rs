//! A value of the document is a constant: no instance owns it, so nothing the
//! document admits may change it.

use crate::support::{Fixture, Made, Outcome};
use visual::authoring::{Refactor, StructureError};
use visual::graph::{DataType, Kind, Pin, SymbolId};
use visual::semantic::{Access, Scope, SymbolError};

const REFUSED: Option<StructureError> = Some(StructureError::Symbol(SymbolError::ConstantValue));

fn access(fixture: &Fixture, id: SymbolId) -> Made<Access> {
    let symbols = fixture.authoring.symbols();
    Ok(symbols.variable(id).ok_or("no variable")?.access)
}

#[test]
fn a_value_of_the_document_is_not_made_writable() -> Outcome {
    let mut fixture = Fixture::new()?;
    let id = fixture.declare(&Refactor::CreateConstant(DataType::Float))?;
    let change = Refactor::SetAccess {
        id,
        access: Access::ReadWrite,
    };
    assert_eq!(fixture.authoring.plan(&change).err(), REFUSED);
    Ok(())
}

#[test]
fn a_member_taken_from_its_class_is_left_a_constant() -> Outcome {
    let mut fixture = Fixture::new()?;
    let class = fixture.declare(&Refactor::CreateClass)?;
    let id = fixture.declare(&Refactor::CreateVariable {
        scope: Scope::Class(class),
        ty: DataType::Float,
    })?;
    assert_eq!(access(&fixture, id)?, Access::ReadWrite);
    fixture.plan_commit(&Refactor::SetOwner { id, owner: None })?;
    assert_eq!(access(&fixture, id)?, Access::ReadOnly);
    fixture.undo()?;
    assert_eq!(access(&fixture, id)?, Access::ReadWrite);
    Ok(())
}

#[test]
fn an_input_promoted_outside_a_function_is_a_constant() -> Outcome {
    let mut fixture = Fixture::new()?;
    let node = fixture.place(Kind::ToFloat)?;
    let session = fixture.authoring.session(fixture.main);
    let input = session
        .and_then(|session| session.graph().node(node))
        .and_then(|node| node.inputs().first().map(|spec| spec.pin))
        .ok_or("no input")?;
    let id = fixture.declare(&Refactor::Promote {
        graph: fixture.main,
        endpoint: fixture.endpoint(node, input),
        output: false,
    })?;
    assert_eq!(access(&fixture, id)?, Access::ReadOnly);
    Ok(())
}

#[test]
fn an_output_is_not_promoted_to_a_value_of_the_document() -> Outcome {
    let mut fixture = Fixture::new()?;
    let node = fixture.place(Kind::Literal(DataType::Integer))?;
    let before = fixture.snapshot()?;
    let promote = Refactor::Promote {
        graph: fixture.main,
        endpoint: fixture.endpoint(node, Pin::Value),
        output: true,
    };
    assert_eq!(fixture.authoring.plan(&promote).err(), REFUSED);
    assert_eq!(fixture.snapshot()?, before);
    Ok(())
}
