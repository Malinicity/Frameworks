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

#[test]
fn compiling_a_document_that_imports_a_class_finds_the_document_that_declares_it() -> Outcome {
    use crate::studio::{Message, build::Msg};
    let (mut studio, _) = importing()?;
    drop(studio.update(Message::Build(Msg::Compile)));
    let stamp = studio.workspace.build_stamp();
    assert_eq!(
        studio.build.label(stamp),
        "Compiled",
        "{:?}",
        studio.build.lines
    );
    Ok(())
}

#[test]
fn a_document_whose_import_is_not_there_is_refused_and_not_compiled_without_it() -> Outcome {
    let (studio, _) = importing()?;
    let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    let refusal = match compiler::Input::capture(document.authoring(), |_| None) {
        Ok(_) => return Err(GraphError::Unresolved),
        Err(refusal) => refusal,
    };
    assert_eq!(refusal.reason.id(), "FC0001");
    Ok(())
}

#[test]
fn a_taken_interface_that_its_class_has_outgrown_is_refused_at_compile() -> Outcome {
    use crate::studio::{Message, build::Msg};
    let (mut studio, import) = importing()?;
    act(&mut studio, Act::TakeMembers(import));
    let importing_key = studio.workspace.active.document();
    let (source, class) = {
        let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
        let import = document
            .authoring()
            .symbols()
            .imports
            .first()
            .ok_or(GraphError::Unresolved)?;
        (import.document, import.symbol)
    };
    let declaring = studio
        .workspace
        .documents()
        .iter()
        .find(|document| document.id() == source)
        .map(|document| document.key())
        .ok_or(GraphError::Unresolved)?;
    studio.workspace.activate(declaring);
    drop(studio.shown(""));
    studio.follow_declarations();
    act(&mut studio, Act::Create(NewSymbol::ClassMember(class)));
    studio.workspace.activate(importing_key);
    drop(studio.update(Message::Build(Msg::Compile)));
    assert!(
        studio.build.generated.is_none(),
        "a stale interface compiled"
    );
    assert!(
        studio
            .build
            .lines
            .iter()
            .any(|line| line.text.contains("FC0002")),
        "{:?}",
        studio.build.lines
    );
    Ok(())
}

#[test]
fn a_build_is_stale_when_a_document_it_imports_changes() -> Outcome {
    use crate::studio::{Message, build::Msg};
    let (mut studio, _) = importing()?;
    let importing_key = studio.workspace.active.document();
    drop(studio.update(Message::Build(Msg::Compile)));
    let before = studio.workspace.build_stamp();
    assert_eq!(studio.build.label(before), "Compiled");
    // Change the document that declares the class, then come back.
    let wanted = studio.workspace.document().and_then(|document| {
        let imports = &document.authoring().symbols().imports;
        imports.first().map(|import| import.document)
    });
    let declaring = studio
        .workspace
        .documents()
        .iter()
        .find(|document| Some(document.id()) == wanted)
        .map(|document| document.key());
    let declaring = declaring.ok_or(GraphError::Unresolved);
    assert!(declaring.is_ok(), "no second document");
    let declaring = declaring?;
    studio.workspace.activate(declaring);
    drop(studio.shown(""));
    studio.follow_declarations();
    let own = studio
        .workspace
        .document()
        .map(|document| document.authoring().stamp());
    act(&mut studio, Act::Create(NewSymbol::Class));
    let own_after = studio
        .workspace
        .document()
        .map(|document| document.authoring().stamp());
    assert_ne!(
        own, own_after,
        "the stamp of the changed document did not move"
    );
    studio.workspace.activate(importing_key);
    let after = studio.workspace.build_stamp();
    assert_ne!(before, after, "the stamp ignores the imported document");
    assert_eq!(studio.build.label(after), "Stale");
    Ok(())
}

#[test]
fn a_target_in_another_document_brings_that_document_forward() -> Result<(), String> {
    use crate::studio::{Message, build::Msg, build::Target};
    let (mut studio, class) = importing().map_err(|error| error.message().to_owned())?;
    let front = studio.workspace.active.document();
    let declaring = studio
        .workspace
        .documents()
        .iter()
        .find(|document| document.key() != front)
        .ok_or(String::from("no second document"))?;
    let (key, number) = (declaring.key(), declaring.id().number());
    // The target names the other document; the one in front is not it.
    drop(studio.update(Message::Build(Msg::Goto(Target::Declaration {
        document: number,
        symbol: class,
    }))));
    assert_eq!(studio.workspace.active.document(), key);
    // A document that is not open is said, and nothing moves.
    drop(studio.update(Message::Build(Msg::Goto(Target::Declaration {
        document: number.wrapping_add(1),
        symbol: class,
    }))));
    assert_eq!(studio.status, "That document is not open");
    assert_eq!(studio.workspace.active.document(), key);
    Ok(())
}
