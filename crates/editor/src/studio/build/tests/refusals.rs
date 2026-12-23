//! What a project that cannot be built says of its documents, where there is
//! no window to lead to a node.

use super::{Outcome, compiled, studio};
use crate::studio::build::compile::{Part, part};
use crate::studio::build::export::Event;
use crate::studio::build::place::{place, placed};
use crate::studio::build::project::Folder;
use crate::studio::build::target::flags;
use crate::studio::build::{Level, Line, Msg, Target, summary};
use crate::studio::contents::{self, TalkMsg, TreeMsg};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::reference::tests::{class, entry, method, plain};
use crate::studio::reference::{self, Reading, Shared};
use crate::studio::{DockTab, Message, Studio};
use compiler::{Origin, Use};
use std::fs;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use visual::authoring::{Authoring, Refactor};
use visual::catalog::{Catalog, Entry, Form, Owner};
use visual::document::{DocumentId, GraphId, encode};
use visual::graph::{DataType, Kind, NodeId, Pin, Position, SymbolId};
use visual::semantic::{NativeSort, Receiver, Scope, TreeField};

fn declared(authoring: &mut Authoring, refactor: &Refactor) -> Result<SymbolId, &'static str> {
    let plan = authoring.plan(refactor).map_err(|error| error.message())?;
    let done = authoring.commit(plan).map_err(|error| error.message())?;
    done.symbol.ok_or("nothing was declared")
}

/// The documents of the project, as a build reads them.
fn parts_of(folder: &Folder) -> Result<Vec<Part>, &'static str> {
    let closed = folder.closed(&[], &AtomicBool::new(false));
    let closed = closed.map_err(|_| "it was not read")?.into_iter();
    let parts = closed.map(|(held, data)| part(None, folder.shown(&held.path), &data));
    let parts: Result<_, _> = parts.collect();
    parts.map_err(|_| "it was not read")
}

/// A saved document with a class `Bird`, a variable `puffin` and two nodes, and
/// those nodes.
fn saved() -> Result<(String, NodeId, NodeId), &'static str> {
    let id = DocumentId::new(0x51);
    let mut authoring = Authoring::new(id, []).map_err(|error| error.message())?;
    let made = authoring.create_graph("Main");
    made.map_err(|error| error.message())?;
    let class = declared(&mut authoring, &Refactor::CreateClass)?;
    let name = "Bird".into();
    declared(&mut authoring, &Refactor::Rename { id: class, name })?;
    let kind = Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Integer,
    };
    let id = declared(&mut authoring, &kind)?;
    let name = "puffin".into();
    declared(&mut authoring, &Refactor::RenameVariable { id, name })?;
    let main = GraphId::new(0);
    let kind = Kind::Literal(DataType::Integer);
    let placed = authoring.place(main, kind, Position::new(0, 0));
    let node = placed.map_err(|error| error.message())?;
    let node = node.ok_or("nothing was placed")?;
    let second = authoring.place(main, Kind::AddInteger, Position::new(300, 0));
    let second = second.map_err(|error| error.message())?;
    let second = second.ok_or("nothing was placed")?;
    let held = authoring.snapshot().map_err(|_| "it did not save")?;
    let text = encode(&held).map_err(|_| "it did not encode")?;
    Ok((text, node, second))
}

#[test]
fn a_document_of_the_project_that_cannot_be_read_says_what_in_it_is_wrong() -> Outcome {
    let root = std::env::temp_dir().join("frameworks-refused-document");
    fs::create_dir_all(&root).map_err(|_| "no folder")?;
    let text = saved()?.0.replace("puffin", "bird");
    fs::write(root.join("game.fwdoc"), text).map_err(|_| "not written")?;
    let folder = Folder::of(&root).ok_or("no folder")?;
    let said = folder.closed(&[], &AtomicBool::new(false)).err();
    let said = said.ok_or("it was read")?;
    assert!(said.contains("game.fwdoc: "), "{said}");
    assert!(
        said.ends_with("(variable \"bird\" and class \"Bird\")"),
        "{said}"
    );
    fs::remove_dir_all(&root).map_err(|_| "not removed")
}

/// What rustc says of generated code has no place in it: the graph and the node
/// are written after it, for the window and for where there is none.
#[test]
fn a_line_that_leads_to_a_node_says_which() -> Outcome {
    let root = std::env::temp_dir().join("frameworks-placed-line");
    fs::create_dir_all(&root).map_err(|_| "no folder")?;
    let (text, node, _) = saved()?;
    fs::write(root.join("game.fwdoc"), text).map_err(|_| "not written")?;
    let folder = Folder::of(&root).ok_or("no folder")?;
    let line = Line {
        level: Level::Error,
        text: String::from("error: broken"),
        target: Some(Target::Node {
            document: 0x51,
            graph: GraphId::new(0),
            node,
        }),
    };
    let mut lines = [line];
    placed(&parts_of(&folder)?, &mut lines);
    let [said] = lines;
    let place = "error: broken · game.fwdoc · Main · ";
    assert!(said.text.starts_with(place), "{}", said.text);
    assert!(said.text.ends_with(" (node 0)"), "{}", said.text);
    fs::remove_dir_all(&root).map_err(|_| "not removed")
}

/// A node of a collapsed graph is told with the use that reached it, and with
/// the input that is to blame.
#[test]
fn a_place_names_the_use_it_was_reached_through_and_the_input() -> Outcome {
    let root = std::env::temp_dir().join("frameworks-reached-place");
    fs::create_dir_all(&root).map_err(|_| "no folder")?;
    let (text, value, sum) = saved()?;
    fs::write(root.join("game.fwdoc"), text).map_err(|_| "not written")?;
    let folder = Folder::of(&root).ok_or("no folder")?;
    let main = GraphId::new(0);
    let through = [Use {
        graph: main,
        node: value,
    }];
    let origin = Origin::node(DocumentId::new(0x51), main, sum, &through);
    let parts = parts_of(&folder)?;
    let told = place(&parts, &origin.input(Pin::Left));
    assert!(told.contains("game.fwdoc · Main · "), "{told}");
    assert!(told.contains(" (node 0) · Main · "), "{told}");
    assert!(told.ends_with(" (node 1) · input A"), "{told}");
    fs::remove_dir_all(&root).map_err(|_| "not removed")
}

/// What marks a node is read from the output, so the two cannot disagree.
#[test]
fn a_node_is_marked_with_the_worst_of_what_the_output_says_of_it() -> Outcome {
    let (first, second) = (GraphId::new(0), GraphId::new(1));
    let (_, one, two) = saved()?;
    let line = |level, document, graph, node| Line {
        level,
        text: String::new(),
        target: Some(Target::Node {
            document,
            graph,
            node,
        }),
    };
    let said = [
        line(Level::Warning, 0x51, first, one),
        line(Level::Error, 0x51, first, one),
        line(Level::Note, 0x51, first, one),
        line(Level::Warning, 0x51, first, two),
        line(Level::Error, 0x52, first, two),
        line(Level::Error, 0x51, second, two),
    ];
    let marked: Vec<_> = flags(&said, 0x51, first)
        .into_iter()
        .map(|flag| (flag.node, flag.level, flag.said.len()))
        .collect();
    assert_eq!(marked, [(one, Level::Error, 3), (two, Level::Warning, 1)]);
    assert_eq!(summary(&said).as_deref(), Some("3 errors · 2 warnings"));
    Ok(())
}

/// The engine's `Node`, and with `strike` a class `Enemy` of an extension of the
/// project with a static method `strike` of that revision.
fn read(reading: Reading, strike: Option<u64>) -> Result<Shared, &'static str> {
    let node = class("Node", &[], Vec::new());
    let enemy = strike.map(|revision| {
        let mut form = method(Vec::new(), Some(plain(DataType::Integer)), false);
        if let Form::Method { receiver, .. } = &mut form {
            *receiver = Receiver::Static;
        }
        let members = Vec::from([Entry {
            revision,
            ..entry("strike", form)
        }]);
        Owner {
            sort: NativeSort::Script {
                uid: "".into(),
                path: "".into(),
                engine: "Node".into(),
            },
            ..class("Enemy", &["Node"], members)
        }
    });
    let owners = std::iter::once(node).chain(enemy).collect();
    let made = Catalog::new("engine", owners, Vec::new()).ok_or("not well formed")?;
    Ok(Shared::new(made, true, reading))
}

/// A build holds what the documents use of an extension to what was last read of
/// the project, and asks the engine nothing.
#[test]
fn a_member_of_an_extension_class_that_was_last_read_otherwise_is_refused() -> Outcome {
    let mut studio = studio()?;
    studio.reference.know(read(Reading::Kept, Some(1))?);
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::Function))));
    drop(studio.update(Message::Search(String::from("strike"))));
    drop(studio.update(Message::Reference(reference::Msg::Pick(0))));
    let node = studio.selected().ok_or("not placed")?;
    let mut told = |held: Shared| {
        studio.reference.know(held);
        compiled(&mut studio)?;
        let lines = studio.build.lines.iter();
        let refused = lines.filter(|line| line.level == Level::Error);
        Ok::<_, &str>(
            refused
                .map(|line| {
                    let at =
                        matches!(&line.target, Some(Target::Node { node: at, .. }) if *at == node);
                    (line.text.clone(), at)
                })
                .collect::<Vec<_>>(),
        )
    };
    let none = told(read(Reading::Kept, Some(1))?)?;
    assert!(none.is_empty(), "{none:?}");
    for (held, code) in [(Some(2), "FC0030"), (None, "FC0031")] {
        let said = told(read(Reading::Kept, held)?)?;
        let found = said.iter().any(|(text, at)| text.contains(code) && *at);
        assert!(found, "{code} {said:?}");
    }
    // Nothing was read of the project, so nothing is known against it.
    let unread = told(read(Reading::Never, None)?)?;
    assert!(unread.is_empty(), "{unread:?}");
    Ok(())
}

/// Cancelling is the author's own choice, and is not counted against the game.
#[test]
fn an_export_that_was_canceled_is_no_error() -> Outcome {
    let mut desk = studio()?;
    desk.build.exporting = Some(Arc::new(AtomicBool::new(true)));
    let done = Event::Done(Err(String::from("Canceled")));
    drop(desk.update(Message::Build(Msg::Export(done))));
    assert_eq!(desk.status, "Export canceled · the game was not exported");
    assert_eq!(summary(&desk.build.lines), None);
    Ok(())
}

#[test]
fn a_beat_the_build_refuses_leads_to_its_own_dialogue_and_beat() -> Outcome {
    let mut studio = studio()?;
    let declare = |studio: &mut Studio| {
        drop(studio.update(Message::Declare(Act::Create(NewSymbol::Dialogue))));
        studio.declarations.selected().ok_or("no dialogue")
    };
    let add = |studio: &mut Studio, kind| {
        let message = contents::Msg::Talk(TalkMsg::Add(kind));
        drop(studio.update(Message::Content(message)));
    };
    let first = declare(&mut studio)?;
    add(&mut studio, "say");
    for act in [Act::Name(String::from("Greeting")), Act::CommitName] {
        drop(studio.update(Message::Declare(act)));
    }
    let second = declare(&mut studio)?;
    assert_ne!(first, second, "{}", studio.status);
    add(&mut studio, "say");
    // A call that names no dialogue.
    add(&mut studio, "call");
    compiled(&mut studio)?;
    let held = studio.workspace.document().ok_or("no document")?;
    let document = held.id().number();
    let line = studio.build.lines.first().ok_or("nothing was said")?;
    assert!(line.text.contains("FC0033"), "{}", line.text);
    let target = line.target.ok_or("the line leads nowhere")?;
    let expected = Target::Beat {
        document,
        symbol: second,
        beat: 1,
    };
    assert_eq!(target, expected);
    drop(studio.update(Message::Declare(Act::Select(first))));
    drop(studio.update(Message::Dock(DockTab::Output)));
    drop(studio.update(Message::Build(Msg::Goto(target))));
    assert_eq!(studio.declarations.selected(), Some(second));
    assert_eq!(studio.dock, DockTab::Dialogue);
    assert_eq!(studio.contents.talk.shown, Some(1));
    // A beat that was taken away since is not replaced by another.
    let message = contents::Msg::Talk(TalkMsg::Remove(1));
    drop(studio.update(Message::Content(message)));
    drop(studio.update(Message::Build(Msg::Goto(target))));
    assert_eq!(studio.contents.talk.shown, None);
    assert_eq!(studio.status, "That beat is gone");
    Ok(())
}

#[test]
fn a_state_the_build_refuses_leads_to_its_own_tree_and_state() -> Outcome {
    let mut studio = studio()?;
    drop(studio.update(Message::Declare(Act::Create(NewSymbol::StateTree))));
    let tree = studio.declarations.selected().ok_or("no tree")?;
    let edit = |studio: &mut Studio, message| {
        drop(studio.update(Message::Content(contents::Msg::Tree(message))));
    };
    edit(&mut studio, TreeMsg::AddState);
    let name = TreeField::Name;
    edit(&mut studio, TreeMsg::Type(name, String::from("Fine")));
    edit(&mut studio, TreeMsg::Commit(name));
    // No table of attributes holds the first one.
    edit(&mut studio, TreeMsg::PickAsks("attribute"));
    compiled(&mut studio)?;
    let held = studio.workspace.document().ok_or("no document")?;
    let document = held.id().number();
    let line = studio.build.lines.first().ok_or("nothing was said")?;
    assert!(line.text.contains("FC0033"), "{}", line.text);
    assert!(line.text.contains("attribute"), "{}", line.text);
    assert!(line.text.ends_with(" · Fine"), "{}", line.text);
    let target = line.target.ok_or("the line leads nowhere")?;
    let expected = Target::State {
        document,
        symbol: tree,
        state: 1,
    };
    assert_eq!(target, expected);
    edit(&mut studio, TreeMsg::Open(0));
    drop(studio.update(Message::Dock(DockTab::Output)));
    drop(studio.update(Message::Build(Msg::Goto(target))));
    assert_eq!(studio.declarations.selected(), Some(tree));
    assert_eq!(studio.dock, DockTab::StateTree);
    assert_eq!(studio.contents.tree.open, 1);
    // A state that was taken away since is not replaced by another.
    edit(&mut studio, TreeMsg::Remove);
    drop(studio.update(Message::Build(Msg::Goto(target))));
    assert_eq!(studio.contents.tree.open, 0);
    assert_eq!(studio.status, "That state is gone");
    Ok(())
}
