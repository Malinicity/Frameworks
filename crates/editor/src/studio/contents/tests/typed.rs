//! What the fields of a state tree take: typed conditions and picked rows.

use super::super::TreeMsg;
use super::super::tree::Typed;
use super::trees::{set, state, tree};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::{Message, Studio};
use visual::graph::GraphError;
use visual::semantic::{TreeField, TreeValue, VariablePart};

fn opened() -> Result<Studio, GraphError> {
    let mut studio = Studio::new()?;
    studio.workspace.create()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
    drop(studio.update(Message::Search(String::new())));
    Ok(studio)
}

#[test]
fn nested_tags_and_held_effects_are_typed_into_a_state() -> Result<(), GraphError> {
    let mut studio = opened()?;
    let nested = "Is.Armed, any(Is.Hurt, none(Is.Scared))";
    set(&mut studio, TreeField::Requires, nested);
    set(&mut studio, TreeField::Effects, "Ward");
    assert_eq!(state(&studio, 0)?.shown(TreeField::Requires), nested);
    assert_eq!(state(&studio, 0)?.shown(TreeField::Effects), "Ward");

    set(&mut studio, TreeField::Requires, "any(Is.Hurt");
    assert!(studio.declarations.error.is_some());
    let typed = (Typed::Field(TreeField::Requires), "any(Is.Hurt".into());
    assert_eq!(studio.contents.tree.typed, Some(typed));
    assert_eq!(state(&studio, 0)?.shown(TreeField::Requires), nested);
    Ok(())
}

#[test]
fn a_row_a_variable_reads_is_picked_by_its_name() -> Result<(), GraphError> {
    let mut studio = opened()?;
    tree(&mut studio, TreeMsg::AddVariable);
    tree(&mut studio, TreeMsg::PickKind(0, "items"));
    let picked = TreeMsg::PickSource(0, VariablePart::Start, "herb".into());
    tree(&mut studio, picked);

    let held = studio.content().and_then(|held| held.state_tree());
    let start = held.and_then(|tree| tree.variables.first().map(|held| held.start.clone()));
    assert_eq!(start, Some(TreeValue::Items("herb".into())));
    Ok(())
}
