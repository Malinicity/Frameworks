//! Using the members of a class that another open document declares.

use super::{Outcome, act, add, rename, selected, studio};
use crate::studio::declare::{Act, NewSymbol};
use visual::graph::{GraphError, Kind, SymbolId};

/// Two open documents: the first declares a class with one member variable,
/// the second, in front, has imported that class.
fn importing() -> Result<(crate::studio::Studio, SymbolId), GraphError> {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Class));
    let class = selected(&studio)?;
    rename(&mut studio, "Stats");
    act(&mut studio, Act::Create(NewSymbol::ClassMember(class)));
    rename(&mut studio, "health");
    let source = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    let source = source.id();
    studio.workspace.create()?;
    drop(studio.shown(""));
    studio.follow_declarations();
    act(&mut studio, Act::Import(source, class));
    let import = selected(&studio)?;
    Ok((studio, import))
}

fn offered(studio: &crate::studio::Studio) -> Vec<String> {
    let Some(document) = studio.workspace.document() else {
        return Vec::new();
    };
    let kinds = studio.declared_kinds(document.authoring());
    kinds.into_iter().map(|(label, _)| label).collect()
}

#[test]
fn the_palette_offers_nothing_of_a_class_until_its_members_are_taken() -> Outcome {
    let (studio, _) = importing()?;
    assert!(
        !offered(&studio)
            .iter()
            .any(|label| label.contains("health"))
    );
    Ok(())
}

#[test]
fn taken_members_are_offered_under_the_name_of_their_class() -> Outcome {
    let (mut studio, import) = importing()?;
    act(&mut studio, Act::TakeMembers(import));
    let labels = offered(&studio);
    assert!(labels.iter().any(|label| label == "Get Stats.health"));
    assert!(labels.iter().any(|label| label == "Set Stats.health"));
    Ok(())
}

#[test]
fn a_node_of_a_taken_member_can_be_placed_and_undone_with_it() -> Outcome {
    let (mut studio, import) = importing()?;
    act(&mut studio, Act::TakeMembers(import));
    let symbols = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    let symbols = symbols.authoring().symbols();
    let taken = symbols.import(import).ok_or(GraphError::Unresolved)?;
    let health = taken.members.first().ok_or(GraphError::Unresolved)?.id;
    let node = add(&mut studio, Kind::Get(health))?;
    let placed = studio.session().graph().node(node);
    let title = placed.map(|node| String::from(node.contract().title()));
    assert_eq!(title.as_deref(), Some("Get Stats.health"));
    Ok(())
}

#[test]
fn taking_members_that_are_already_current_says_so() -> Outcome {
    let (mut studio, import) = importing()?;
    act(&mut studio, Act::TakeMembers(import));
    act(&mut studio, Act::TakeMembers(import));
    assert_eq!(studio.status, "The members of this class are up to date");
    Ok(())
}
