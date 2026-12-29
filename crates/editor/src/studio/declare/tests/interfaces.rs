//! Using the members of a class that another open document declares.

use super::{Outcome, act, add, rename, selected, studio};
use crate::studio::declare::{Act, ClassChange, NewSymbol};
use visual::authoring::Refactor;
use visual::graph::{DataType, Element, Flow, GraphError, Kind, Listen, Service, SymbolId};
use visual::semantic::{ClassSort, Purity};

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
    act(&mut studio, Act::Import(source, Some(class)));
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
fn an_heir_is_given_values_and_the_nodes_that_tell_it_apart() -> Outcome {
    let (mut studio, import) = importing()?;
    act(&mut studio, Act::TakeMembers(import));
    act(&mut studio, Act::Create(NewSymbol::Class));
    let heir = selected(&studio)?;
    rename(&mut studio, "Heir");
    act(&mut studio, Act::Base(Some(import)));
    let found = |studio: &crate::studio::Studio| {
        let symbols = studio.authoring()?.symbols();
        let (member, _) = *symbols.inherited_variables(heir).first()?;
        let start = symbols.start(heir, member).cloned();
        Some((
            member,
            start,
            symbols.class(heir)?.sort == ClassSort::Abstract,
        ))
    };
    let (member, before, _) = found(&studio).ok_or(GraphError::Unresolved)?;
    let typed = ClassChange::Typed(member, String::from("12"));
    for change in [
        typed,
        ClassChange::Commit(member),
        ClassChange::Abstract(true),
    ] {
        act(&mut studio, Act::Class(change));
    }
    let (_, after, is_abstract) = found(&studio).ok_or(GraphError::Unresolved)?;
    assert!(is_abstract && before != after);
    act(&mut studio, Act::Class(ClassChange::Inherit(member)));
    let (_, now, _) = found(&studio).ok_or(GraphError::Unresolved)?;
    assert_eq!(now, before);
    let labels = offered(&studio);
    for label in ["Is valid · Heir", "Is a Heir", "Cast to Heir"] {
        assert!(labels.iter().any(|held| held == label), "{label}");
    }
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
    let (mut studio, _) = importing()?;
    compile(&mut studio)?;
    assert_eq!(studio.build_label(), "Compiled", "{:?}", studio.build.lines);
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
    let first = refusal.all().first().ok_or(GraphError::Unresolved)?;
    assert_eq!(first.reason.id(), "FC0001");
    Ok(())
}

#[test]
fn a_taken_interface_that_its_class_has_outgrown_is_refused_at_compile() -> Outcome {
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
        (
            import.document,
            import.symbol.ok_or(GraphError::Unresolved)?,
        )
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
    compile(&mut studio)?;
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
    let (mut studio, _) = importing()?;
    let importing_key = studio.workspace.active.document();
    compile(&mut studio)?;
    assert_eq!(studio.build_label(), "Compiled");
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
    assert_eq!(studio.build_label(), "Stale");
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

/// Compile the document in front as the interface does, without waiting on a
/// thread for it.
fn compile(studio: &mut crate::studio::Studio) -> Result<(), GraphError> {
    let work = studio.admit(false).ok_or(GraphError::Unresolved)?;
    let token = work.token();
    let finished = work.run();
    drop(studio.conclude(token, finished));
    Ok(())
}

#[test]
fn a_signal_is_joined_to_a_function_chosen_in_the_inspector() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Interface));
    act(&mut studio, Act::Create(NewSymbol::Class));
    let class = selected(&studio)?;
    let interface = studio.workspace.document().and_then(|held| {
        let mut classes = held.authoring().symbols().classes.iter();
        Some(classes.find(|held| held.sort == ClassSort::Interface)?.id)
    });
    let interface = interface.ok_or(GraphError::Unresolved)?;
    act(&mut studio, Act::Class(ClassChange::Has(interface, true)));
    act(&mut studio, Act::Create(NewSymbol::Signal(Some(class))));
    let signal = selected(&studio)?;
    act(&mut studio, Act::Create(NewSymbol::Function));
    let method = selected(&studio)?;
    act(&mut studio, Act::Owner(Some(class)));
    let [link, ..] = Listen::of(signal);
    add(&mut studio, Kind::Listen(link))?;
    let joined = Listen {
        method: Some(method),
        ..link
    };
    act(&mut studio, Act::Recast(Kind::Listen(joined)));
    let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    let authoring = document.authoring();
    assert!(authoring.symbols().inherits(class, interface));
    assert!(authoring.symbols().answers(signal, method));
    let graph = studio.session().graph();
    assert!(
        graph
            .nodes()
            .any(|held| held.kind() == Kind::Listen(joined))
    );
    Ok(())
}

/// A connection runs its function at once, so one that waits is not offered for it.
#[test]
fn a_function_that_waits_does_not_answer_a_signal() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Class));
    let class = selected(&studio)?;
    act(&mut studio, Act::Create(NewSymbol::Signal(Some(class))));
    let signal = selected(&studio)?;
    act(&mut studio, Act::Create(NewSymbol::Function));
    let method = selected(&studio)?;
    act(&mut studio, Act::Owner(Some(class)));
    let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    assert!(document.authoring().symbols().answers(signal, method));
    let waits = Refactor::SetPurity {
        id: method,
        purity: Purity::Waits,
    };
    act(&mut studio, Act::Function(Box::new(waits)));
    let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    let symbols = document.authoring().symbols();
    assert!(symbols.waits(method));
    assert!(!symbols.answers(signal, method));
    Ok(())
}

/// What a node makes can be gone through, though nothing declares its type.
#[test]
fn the_list_a_node_makes_is_offered_the_nodes_of_a_list() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Class));
    let class = selected(&studio)?;
    act(&mut studio, Act::Tool(true));
    let made = DataType::List(Element::Object(class));
    let each = Kind::Flow(Flow::Each(made));
    let offered = |studio: &crate::studio::Studio| -> Result<bool, GraphError> {
        let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
        let kinds = studio.declared_kinds(document.authoring());
        Ok(kinds.iter().any(|(_, kind)| *kind == each))
    };
    assert!(!offered(&studio)?);
    add(&mut studio, Kind::Service(Service::Selected, Some(class)))?;
    assert!(offered(&studio)?);
    Ok(())
}

#[test]
fn two_references_of_a_class_can_be_compared() -> Outcome {
    let (studio, _) = importing()?;
    let labels = offered(&studio);
    assert!(
        labels.iter().any(|label| label == "A = B · Stats"),
        "{labels:?}"
    );
    Ok(())
}
