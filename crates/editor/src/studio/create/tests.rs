//! What the letter of the beginning makes.

use crate::graph::Made;
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::reference::tests::{class, entry, method};
use crate::studio::reference::{self, Reading, Shared};
use crate::studio::{Message, Studio};
use std::error::Error;
use visual::authoring::Extraction;
use visual::catalog::{Catalog, Form};
use visual::document::GraphId;
use visual::graph::{Kind, NodeId, Position};

type Outcome = Result<(), Box<dyn Error>>;

const HAS_ONE: &str = "The class already has its beginning";

fn at() -> Position {
    Position::new(320, 200)
}

fn send(studio: &mut Studio, message: Message) {
    drop(studio.update(message));
}

fn act(studio: &mut Studio, act: Act) {
    send(studio, Message::Declare(act));
}

/// An editor that knows when a node is ready, in front of the graph of a new
/// function of a class of nodes.
fn studio() -> Result<Studio, Box<dyn Error>> {
    let parameters = Vec::new();
    let members = Vec::from([
        entry("_ready", method(Vec::new(), None, true)),
        entry("ready", Form::Signal { parameters }),
    ]);
    let owners = Vec::from([class("Node", &[], members)]);
    let catalog = Catalog::new("engine", owners, Vec::new()).ok_or("not well formed")?;
    let mut studio = Studio::new().map_err(|error| error.message())?;
    studio.workspace.create().map_err(|error| error.message())?;
    drop(studio.shown(""));
    studio.follow_declarations();
    let shared = Shared::new(catalog, true, Reading::Alone);
    studio.reference.know(shared);
    act(&mut studio, Act::Create(NewSymbol::Class));
    function(&mut studio)?;
    Ok(studio)
}

/// Another function of the class, with its graph in front.
fn function(studio: &mut Studio) -> Result<GraphId, Box<dyn Error>> {
    let symbols = studio.authoring().ok_or("no document")?.symbols();
    let class = symbols.classes.first().ok_or("no class")?.id;
    act(studio, Act::Create(NewSymbol::Function));
    act(studio, Act::Owner(Some(class)));
    Ok(studio.workspace.active.graph())
}

fn held(studio: &mut Studio) {
    let (tab, revision) = (studio.workspace.active, studio.session().revision());
    send(studio, Message::Create(tab, revision, Made::Begin, at()));
}

/// The events of a node being ready in `graph`.
fn events(studio: &Studio, graph: GraphId) -> Vec<(NodeId, Position)> {
    let Some(authoring) = studio.authoring() else {
        return Vec::new();
    };
    let symbols = authoring.symbols();
    let ready = |kind| match kind {
        Kind::Handler(signal) => symbols
            .native_member(signal)
            .is_some_and(|(_, member)| &*member.name == "ready"),
        _ => false,
    };
    let nodes = authoring.session(graph).into_iter();
    let nodes = nodes.flat_map(|held| held.graph().nodes());
    let found = nodes.filter(|node| ready(node.kind()));
    found.map(|node| (node.id(), node.position())).collect()
}

fn functions(studio: &Studio) -> usize {
    let authoring = studio.authoring();
    authoring.map_or(0, |held| held.symbols().functions.len())
}

#[test]
fn the_beginning_made_is_the_event_of_being_ready_and_only_one() -> Outcome {
    let mut studio = studio()?;
    // A new document opens on an override of `_ready`, which cannot wait.
    send(
        &mut studio,
        Message::Search(String::from("Override _ready")),
    );
    send(&mut studio, Message::Reference(reference::Msg::Pick(0)));
    let graph = studio.workspace.active.graph();
    let before = functions(&studio);

    held(&mut studio);
    let made = events(&studio, graph);
    assert_eq!(made.iter().map(|(_, at)| *at).collect::<Vec<_>>(), [at()]);
    assert_eq!(functions(&studio), before, "nothing was overridden");

    held(&mut studio);
    assert_eq!(events(&studio, graph), made);
    assert_eq!(studio.status, HAS_ONE);
    assert_eq!(studio.selected(), made.first().map(|(id, _)| *id));
    Ok(())
}

#[test]
fn the_beginning_is_found_in_the_graph_that_holds_it() -> Outcome {
    let mut studio = studio()?;
    let first = studio.workspace.active.graph();
    held(&mut studio);
    let second = function(&mut studio)?;

    held(&mut studio);
    assert_eq!(studio.workspace.active.graph(), first);
    assert_eq!(events(&studio, second), []);
    assert_eq!(studio.status, HAS_ONE);
    let found = events(&studio, first);
    assert_eq!(found.len(), 1);
    assert_eq!(studio.selected(), found.first().map(|(id, _)| *id));
    Ok(())
}

#[test]
fn the_beginning_is_not_made_inside_a_collapsed_graph() -> Outcome {
    let mut studio = studio()?;
    let body = studio.workspace.active.graph();
    send(&mut studio, Message::Add(Kind::Branch));
    act(&mut studio, Act::Extract(Extraction::Collapse));
    let symbols = studio.authoring().ok_or("no document")?.symbols();
    let collapsed = symbols.macros.first().ok_or("not collapsed")?.graph;
    act(&mut studio, Act::Goto(collapsed, None));
    assert_eq!(studio.workspace.active.graph(), collapsed);

    held(&mut studio);
    assert_eq!(studio.workspace.active.graph(), body);
    assert_eq!(events(&studio, body).len(), 1);
    assert_eq!(events(&studio, collapsed), []);
    Ok(())
}
