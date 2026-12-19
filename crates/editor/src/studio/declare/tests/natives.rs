//! What the Inspector says of the members of an object of the engine.

use super::{Outcome, act, add, selected, studio};
use crate::studio::declare::{Act, Held, NewSymbol, PortEdit};
use visual::authoring::Refactor;
use visual::catalog::{Card, Offer};
use visual::graph::{DataType, Kind};
use visual::semantic::{Holding, NativeSort};

fn node() -> Offer {
    Offer {
        owner: Card {
            name: "Node".into(),
            sort: NativeSort::Class,
            holding: Holding::Identity,
            lineage: Vec::new(),
            required: Vec::new(),
        },
        member: None,
        classes: Vec::new(),
        domains: Vec::new(),
        open: DataType::Text,
    }
}

#[test]
fn a_function_by_name_is_declared_named_and_given_a_signature() -> Outcome {
    let mut studio = studio()?;
    let main = studio.workspace.active;
    let taken = studio.refactor(&Refactor::Take(Box::new(node())), "Taken");
    let class = taken.ok_or(visual::graph::GraphError::MissingNode)?;
    act(&mut studio, Act::Create(NewSymbol::Stated(class)));
    let id = selected(&studio)?;
    act(&mut studio, Act::Name(String::from("yell")));
    act(&mut studio, Act::CommitName);
    act(&mut studio, Act::Port(false, PortEdit::Add));
    act(&mut studio, Act::Port(true, PortEdit::Add));
    act(
        &mut studio,
        Act::Port(true, PortEdit::Type(0, DataType::Text)),
    );
    let rows = studio.declarations.form().map(|form| form.inputs.len());
    assert_eq!(rows, Some(1));
    act(&mut studio, Act::ApplySignature);
    assert_eq!(studio.declarations.error, None);
    drop(studio.update(crate::studio::Message::OpenGraph(main)));
    let call = add(&mut studio, Kind::Call(id))?;
    let placed = studio.session().graph().node(call);
    let placed = placed.ok_or(visual::graph::GraphError::MissingNode)?;
    assert_eq!(placed.title(), "Dynamic: Node.yell");
    assert_eq!((placed.inputs().len(), placed.outputs().len()), (3, 2));

    // From the node, its definition is where it is changed.
    act(&mut studio, Act::Definition);
    assert_eq!(selected(&studio)?, id);
    let form = studio.declarations.form();
    let held = form.and_then(|form| Some(form.inputs.first()?.held));
    assert_eq!(held, Some(Held::Free));
    act(&mut studio, Act::Delete(id));
    assert!(studio.files.dialog.is_some(), "a node uses it");
    Ok(())
}
