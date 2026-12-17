//! Declaring a function pure from its Inspector.

use super::{Outcome, act, add, selected, studio};
use crate::studio::declare::{Act, NewSymbol};
use visual::graph::{GraphError, Kind};
use visual::semantic::Purity;

#[test]
fn a_call_to_a_function_declared_pure_has_no_execution_pins() -> Outcome {
    let mut studio = studio()?;
    let main = studio.workspace.active;
    act(&mut studio, Act::Create(NewSymbol::Function));
    let function = selected(&studio)?;
    act(&mut studio, Act::Purity(Purity::Pure));
    drop(studio.update(crate::studio::Message::OpenGraph(main)));
    let call = add(&mut studio, Kind::Call(function))?;
    let node = studio.session().graph().node(call);
    let node = node.ok_or(GraphError::MissingNode)?;
    assert!(node.inputs().is_empty() && node.outputs().is_empty());
    Ok(())
}
