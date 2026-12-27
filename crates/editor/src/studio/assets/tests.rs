//! The choices over the files of a real project folder.

use super::{Form, Msg, Sort, read};
use crate::storage::tests::Scratch;
use crate::studio::files::Dialog;
use crate::studio::{Message, Studio};
use std::error::Error;
use std::fs;
use visual::authoring::Refactor;
use visual::graph::{Builtin, DataType, Kind, Literal, Parts, Service};

type Outcome = Result<(), Box<dyn Error>>;

const SCENE: &str = "[gd_scene format=3 uid=\"uid://b1\"]\n\n[node name=\"Foe\" type=\"Body\"]\n\n[node name=\"Arm\" type=\"Body\" parent=\".\"]\n\n[node name=\"Hand\" type=\"Unheard\" parent=\"Arm\"]\n";
const RECORD: &str = "[remap]\n\nimporter=\"texture\"\ntype=\"CompressedTexture2D\"\nuid=\"uid://t1\"\npath=\"res://.godot/imported/a.ctex\"\n";

struct Desk {
    studio: Studio,
    scratch: Scratch,
}

impl Desk {
    fn new() -> Result<Self, Box<dyn Error>> {
        let scratch = Scratch::new()?;
        fs::write(scratch.file("project.godot"), "config_version=5\n")?;
        fs::write(scratch.file("big foe.tscn"), SCENE)?;
        fs::write(scratch.file("face.png"), "")?;
        fs::write(scratch.file("face.png.import"), RECORD)?;
        let mut studio = Studio::new().map_err(|error| error.message())?;
        studio.choose_project(Some(scratch.path().to_path_buf()));
        studio
            .reference
            .know(crate::studio::reference::tests::shared()?);
        Ok(Self { studio, scratch })
    }

    fn say(&mut self, msg: Msg) {
        drop(self.studio.update(Message::Assets(msg)));
    }

    /// Ask, and answer with what the folder holds.
    fn ask(&mut self, msg: Msg) -> Result<&Form, Box<dyn Error>> {
        self.say(msg);
        let form = self.studio.asset_form().ok_or("no dialog")?;
        let (token, class) = (form.token, form.class.clone());
        let found = read(self.scratch.path(), class.as_deref());
        self.say(Msg::Read(token, found));
        match &self.studio.files.dialog {
            Some(Dialog::Assets(form)) => Ok(form),
            _ => Err("no dialog".into()),
        }
    }
}

#[test]
fn a_node_and_a_scene_are_placed_and_a_class_is_made_of_a_root() -> Outcome {
    let mut desk = Desk::new()?;
    let form = desk.ask(Msg::Pick(Sort::Scenes))?;
    let [(at, scene)] = form.rows()[..] else {
        return Err("another number of scenes".into());
    };
    assert_eq!(scene.path, "res://big foe.tscn");
    assert_eq!(scene.nodes.len(), 3);

    // A class nobody here knows is not guessed.
    desk.say(Msg::Node(at, 2));
    let form = desk.studio.asset_form().ok_or("closed")?;
    assert_eq!(form.error, Some(super::UNKNOWN));

    let before = desk.studio.session().graph().nodes().count();
    desk.say(Msg::Take(at));
    assert!(desk.studio.files.dialog.is_none());
    let symbols = desk.studio.authoring().ok_or("no document")?.symbols();
    let mut natives = symbols.natives.iter();
    let class = natives.find(|held| &*held.name == "Body");
    let class = class.ok_or("not taken")?.id;
    let held = desk.studio.session().graph().nodes().last().ok_or("none")?;
    assert_eq!(held.kind(), Kind::Literal(DataType::Stored(class)));
    let stored = Literal::Stored {
        of: class,
        uid: "uid://b1".into(),
        path: "res://big foe.tscn".into(),
    };
    assert_eq!(held.literal(), Some(&stored));
    assert_eq!(desk.studio.session().graph().nodes().count(), before + 1);

    desk.ask(Msg::Pick(Sort::Scenes))?;
    desk.say(Msg::Derive(at));
    let symbols = desk.studio.authoring().ok_or("no document")?.symbols();
    let made = symbols.classes.last().ok_or("no class")?;
    assert_eq!((&*made.name, made.base), ("BigFoe", Some(class)));
    Ok(())
}

#[test]
fn a_node_is_reached_by_its_path_in_one_step() -> Outcome {
    let mut desk = Desk::new()?;
    let class = desk.studio.refactor(&Refactor::CreateClass, "");
    let class = class.ok_or("no class")?;
    let method = desk.studio.refactor(&Refactor::CreateFunction, "");
    let method = method.ok_or("no function")?;
    let owned = Refactor::SetOwner {
        id: method,
        owner: Some(class),
    };
    assert!(desk.studio.refactor(&owned, "").is_some());
    let base = crate::studio::reference::tests::shared()?;
    let base = base.catalog().offer_class("Node").ok_or("no Node")?;
    let base = Box::new(base);
    let extend = Refactor::Extend { class, base };
    assert!(desk.studio.refactor(&extend, "").is_some());
    let symbols = desk.studio.authoring().ok_or("no document")?.symbols();
    let graph = symbols.function(method).ok_or("no function")?.graph;
    let tab = desk.studio.workspace.active.with_graph(graph);
    drop(desk.studio.update(Message::OpenGraph(tab)));
    let rows = desk.ask(Msg::Pick(Sort::Scenes))?.rows();
    let at = rows.first().ok_or("no scene")?.0;
    let before = desk.studio.session().graph().nodes().count();
    desk.say(Msg::Node(at, 1));
    let form = desk.studio.asset_form().map(|form| form.error);
    assert_eq!(form, None);
    let graph = desk.studio.session().graph();
    assert_eq!(graph.nodes().count(), before + 2);
    let find = |kind: Kind| matches!(kind, Kind::Service(Service::Find, Some(_)));
    let find = graph.nodes().find(|node| find(node.kind()));
    let path = find
        .ok_or("no search")?
        .incoming_from(visual::graph::Pin::Slot(0));
    let path = graph
        .node(path.ok_or("not connected")?.node)
        .ok_or("gone")?;
    let arm = Literal::Builtin(Builtin::NodePath, Parts::Text("Arm".into()));
    assert_eq!(path.literal(), Some(&arm));
    drop(desk.studio.update(Message::Undo));
    assert_eq!(desk.studio.session().graph().nodes().count(), before);
    Ok(())
}

#[test]
fn files_are_found_by_class_and_imported_ones_are_resources() -> Outcome {
    let mut desk = Desk::new()?;
    let form = desk.ask(Msg::Using(String::from("Body")))?;
    assert_eq!(form.rows().len(), 1);
    assert_eq!(form.count("res://big foe.tscn"), Some(2));
    desk.studio.files.dialog = None;
    let form = desk.ask(Msg::Pick(Sort::Resources))?;
    let [(_, face)] = form.rows()[..] else {
        return Err("another number of resources".into());
    };
    assert_eq!(face.path, "res://face.png");
    assert_eq!(
        (&*face.uid, &*face.class),
        ("uid://t1", "CompressedTexture2D")
    );
    desk.say(Msg::Filter(String::from("nothing like it")));
    assert!(
        desk.studio
            .asset_form()
            .is_some_and(|form| form.rows().is_empty())
    );
    Ok(())
}

#[test]
fn a_scene_of_the_project_dropped_on_the_window_is_referred_to() -> Outcome {
    let mut desk = Desk::new()?;
    let file = desk.scratch.file("big foe.tscn");
    let res = super::resource_path(desk.scratch.path(), &file).ok_or("not of the project")?;
    assert_eq!(res, "res://big foe.tscn");
    let found = read(desk.scratch.path(), None);
    desk.say(Msg::Located(res, found));
    let held = desk.studio.session().graph().nodes().last().ok_or("none")?;
    assert!(
        matches!(held.kind(), Kind::Literal(DataType::Stored(_))),
        "{}",
        desk.studio.status
    );
    Ok(())
}

#[test]
fn a_file_of_elsewhere_dropped_on_the_window_is_refused() -> Outcome {
    let mut desk = Desk::new()?;
    let other = Scratch::new()?;
    fs::write(other.file("away.tscn"), SCENE)?;
    let before = desk.studio.session().graph().nodes().count();
    desk.say(Msg::Dropped(other.file("away.tscn")));
    assert_eq!(desk.studio.session().graph().nodes().count(), before);
    assert_eq!(desk.studio.status, super::OUTSIDE);
    Ok(())
}
