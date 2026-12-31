//! Leaving a form whose edits were never applied.

use super::{Outcome, act, selected, studio};
use crate::studio::Studio;
use crate::studio::declare::{Act, NewSymbol, PortEdit};
use crate::studio::symbols::Group;
use visual::authoring::Refactor;
use visual::catalog::{Availability, Catalog, Owner};
use visual::graph::{GraphError, SymbolId};
use visual::semantic::{Held, Holding, NativeSort};

#[test]
fn a_function_of_a_class_is_renamed_by_its_own_name() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Class));
    let class = selected(&studio)?;
    act(&mut studio, Act::Name("Door".into()));
    act(&mut studio, Act::CommitName);
    act(&mut studio, Act::Create(NewSymbol::Function));
    let function = selected(&studio)?;
    act(&mut studio, Act::Owner(Some(class)));
    act(&mut studio, Act::Name("press".into()));
    act(&mut studio, Act::CommitName);
    let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    let symbols = document.authoring().symbols();
    let graph = symbols
        .function(function)
        .ok_or(GraphError::Unresolved)?
        .graph;
    assert_eq!(document.authoring().name(graph), Some("Door.press"));
    Ok(())
}

#[test]
fn what_is_made_while_the_code_of_a_class_is_open_is_of_that_class() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Class));
    let class = selected(&studio)?;
    act(&mut studio, Act::Create(NewSymbol::Function));
    // The new function's graph is in front; it has no class yet.
    act(&mut studio, Act::Owner(Some(class)));
    act(&mut studio, Act::Create(NewSymbol::Function));
    let method = selected(&studio)?;
    act(&mut studio, Act::Create(NewSymbol::Signal(None)));
    let signal = selected(&studio)?;
    let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    let symbols = document.authoring().symbols();
    let held = symbols.function(method).ok_or(GraphError::Unresolved)?;
    assert_eq!(held.owner, Some(class));
    let name = document.authoring().name(held.graph);
    assert!(name.is_some_and(|name| name.contains('.')), "{name:?}");
    let owner = symbols.signals.iter().find(|item| item.id == signal);
    assert_eq!(owner.and_then(|item| item.owner), Some(class));
    Ok(())
}

#[test]
fn a_signal_is_offered_and_made_only_for_a_class() -> Outcome {
    let mut studio = studio()?;
    assert_eq!(studio.offered(Group::Signals), []);
    act(&mut studio, Act::Create(NewSymbol::Signal(None)));
    assert_eq!(
        studio.status,
        "A signal belongs to a class: open the code of one, or use its + Member signal"
    );
    let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    assert!(document.authoring().symbols().signals.is_empty());

    let class = in_method(&mut studio)?;
    let offered = studio.offered(Group::Signals);
    assert_eq!(offered, [("+  New signal", NewSymbol::Signal(Some(class)))]);
    Ok(())
}

#[test]
fn a_timeline_is_offered_and_made_only_for_a_class_of_nodes() -> Outcome {
    let mut studio = studio()?;
    let class = in_method(&mut studio)?;
    let timeline = ("+  New timeline", NewSymbol::Timeline(class));
    assert!(studio.offered(Group::Variables).contains(&timeline));

    let owner = Owner {
        name: "Resource".into(),
        sort: NativeSort::Class,
        holding: Holding::Counted,
        lineage: Vec::from([Box::from("RefCounted"), Box::from("Object")]),
        required: Vec::new(),
        creatable: true,
        availability: Availability::Available,
        help: "".into(),
        members: Vec::new(),
    };
    let catalog = Catalog::new("4.8", Vec::from([owner]), Vec::new());
    let catalog = catalog.ok_or(GraphError::Unresolved)?;
    let offer = catalog.offer_class("Resource");
    let offer = offer.ok_or(GraphError::Unresolved)?;
    let take = Refactor::Take(Box::new(offer));
    let base = studio.refactor(&take, "").ok_or(GraphError::Unresolved)?;
    act(&mut studio, Act::Select(class));
    act(&mut studio, Act::Base(Some(base)));

    assert!(!studio.offered(Group::Variables).contains(&timeline));
    act(&mut studio, Act::Create(NewSymbol::Timeline(class)));
    assert_eq!(
        studio.status,
        "A timeline needs a class that is a node: only a node sees time pass."
    );
    let document = studio.workspace.document().ok_or(GraphError::Unresolved)?;
    assert!(document.authoring().symbols().contents.is_empty());
    Ok(())
}

#[test]
fn a_timeline_is_offered_and_made_for_the_widget_in_front() -> Outcome {
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Widget));
    let widget = selected(&studio)?;
    let timeline = ("+  New timeline", NewSymbol::Timeline(widget));
    assert!(studio.offered(Group::Variables).contains(&timeline));

    act(&mut studio, Act::Create(NewSymbol::Timeline(widget)));
    let made = selected(&studio)?;
    assert_ne!(made, widget);
    let owner = studio.content().and_then(|held| match &held.what {
        Held::Timeline(held) => Some(held.owner),
        _ => None,
    });
    assert_eq!(owner, Some(widget));
    // With its timeline in front, the widget is still offered another.
    assert!(studio.offered(Group::Variables).contains(&timeline));
    Ok(())
}

/// A class with a function of it whose graph is in front.
fn in_method(studio: &mut Studio) -> Result<SymbolId, GraphError> {
    act(studio, Act::Create(NewSymbol::Class));
    let class = selected(studio)?;
    act(studio, Act::Create(NewSymbol::Function));
    act(studio, Act::Owner(Some(class)));
    Ok(class)
}

#[test]
fn leaving_a_form_with_edits_that_were_not_applied_says_so() -> Outcome {
    const GONE: &str = "Edits that were not applied are gone";
    let mut studio = studio()?;
    act(&mut studio, Act::Create(NewSymbol::Function));
    let first = selected(&studio)?;
    act(&mut studio, Act::Create(NewSymbol::Function));
    let second = selected(&studio)?;
    // Looking away from an untouched form says nothing.
    act(&mut studio, Act::Select(first));
    act(&mut studio, Act::Select(second));
    assert_ne!(studio.status, GONE);
    act(&mut studio, Act::Port(false, PortEdit::Add));
    act(&mut studio, Act::Select(first));
    assert_eq!(studio.status, GONE);
    // Looking at the graph instead drops the form as well, and says so too.
    act(&mut studio, Act::Select(second));
    act(&mut studio, Act::Port(false, PortEdit::Add));
    studio.status = "";
    studio.select(None);
    assert_eq!(studio.status, GONE);
    Ok(())
}
