//! Headless trials of the properties of a node: what is read, what is staged from it and when
//! it is forgotten. No engine runs.

use super::{Desk, Outcome};
use crate::studio::resource_tools::compose::properties::typed_value;
use crate::studio::resource_tools::compose::{Change, Field, Msg, Stage, Ticket};
use crate::studio::trust::SAFE_MODE;
use builder::{Inspection, Property, PropertyValue, SceneEdit, ValueKind};
use iced::advanced::widget::Tree;
use std::fs;
use std::sync::Arc;
use std::sync::atomic::Ordering;

fn property(name: &str, kind: ValueKind, overridden: bool) -> Property {
    Property {
        name: name.to_owned(),
        kind,
        value: String::from("1"),
        inherited: String::from("0"),
        overridden,
        creatable: Vec::new(),
    }
}

fn inspection(node: &str) -> Arc<Inspection> {
    Arc::new(Inspection {
        node: node.to_owned(),
        from: Some(String::from("res://part.tscn")),
        properties: vec![
            property("visible", ValueKind::Bool, false),
            property("z_index", ValueKind::Int, true),
            property("skew", ValueKind::Float, false),
            property("editor_description", ValueKind::Text, false),
            property("position", ValueKind::Numbers(2), false),
            property("texture", ValueKind::Resource(Vec::new()), false),
            property("remote_path", ValueKind::Node(Vec::new()), false),
            property("transform", ValueKind::Other, false),
        ],
    })
}

impl Desk {
    fn property(&mut self, change: Change) {
        self.say(Msg::Property(change));
    }

    fn asked(&self) -> Result<Ticket, &'static str> {
        match &self.state()?.stage {
            Stage::Reading(ticket) => Ok(ticket.clone()),
            _ => Err("nothing is read"),
        }
    }

    /// The panel on `Held`, with what was read of it.
    fn read_held() -> Result<Self, Box<dyn std::error::Error>> {
        let mut desk = Self::open()?;
        desk.trust()?;
        desk.say(Msg::Select("Held".into()));
        desk.say(Msg::Inspect);
        let ticket = desk.asked()?;
        desk.say(Msg::Inspected(ticket, Ok(inspection("Held"))));
        Ok(desk)
    }
}

#[test]
fn what_is_typed_is_read_as_the_property_takes_it() {
    let read = |kind: &ValueKind, text: &str| typed_value(kind, text).ok();
    assert_eq!(read(&ValueKind::Int, " -3 "), Some(PropertyValue::Int(-3)));
    assert_eq!(read(&ValueKind::Int, "1.5"), None);
    assert_eq!(read(&ValueKind::Float, "inf"), None);
    assert_eq!(
        read(&ValueKind::Numbers(2), "1, -2.5"),
        Some(PropertyValue::Numbers(vec![1.0, -2.5]))
    );
    assert_eq!(read(&ValueKind::Numbers(3), "1, 2"), None);
    assert_eq!(
        read(&ValueKind::Text, ""),
        Some(PropertyValue::Text(String::new()))
    );
    let resource = ValueKind::Resource(Vec::new());
    assert_eq!(read(&resource, "icon.png"), None);
    assert_eq!(
        read(&resource, "res://icon.png"),
        Some(PropertyValue::Resource("res://icon.png".into()))
    );
    assert_eq!(
        read(&ValueKind::Nodes(Vec::new()), "Bag, Held/Mark"),
        Some(PropertyValue::Nodes(vec!["Bag".into(), "Held/Mark".into()]))
    );
    assert_eq!(read(&ValueKind::Other, "x"), None);
}

#[test]
fn a_property_is_given_a_value_and_reset_as_staged_edits() -> Outcome {
    let mut desk = Desk::read_held()?;
    desk.property(Change::Open("skew".into()));
    desk.property(Change::Type("half".into()));
    desk.property(Change::Submit);
    assert!(desk.note().contains("number"), "{}", desk.note());
    desk.property(Change::Type("0.5".into()));
    desk.property(Change::Submit);
    desk.property(Change::Open("visible".into()));
    desk.property(Change::Give(PropertyValue::Bool(false)));
    desk.property(Change::Reset("z_index".into()));
    let text = String::from;
    let staged = [
        SceneEdit::Set {
            node: text("Held"),
            property: text("skew"),
            value: PropertyValue::Float(0.5),
        },
        SceneEdit::Set {
            node: text("Held"),
            property: text("visible"),
            value: PropertyValue::Bool(false),
        },
        SceneEdit::Reset {
            node: text("Held"),
            property: text("z_index"),
        },
    ];
    assert_eq!(desk.state()?.staged, staged, "{}", desk.note());
    // What was read stays shown, with what is staged over it.
    assert!(desk.state()?.inspection().is_some());
    assert_eq!(desk.state()?.staged_for("z_index"), staged.last());
    // Another node was not read.
    desk.say(Msg::Select("A".into()));
    assert!(desk.state()?.inspection().is_none());
    desk.property(Change::Reset("visible".into()));
    assert!(
        desk.note().contains("Read the properties"),
        "{}",
        desk.note()
    );
    assert_eq!(desk.state()?.staged.len(), 3);
    desk.say(Msg::Select("Held".into()));
    assert!(desk.state()?.inspection().is_some());
    // What may have changed is read again.
    desk.say(Msg::Unstage);
    assert!(desk.state()?.inspection().is_none());
    Ok(())
}

#[test]
fn only_files_of_a_class_the_property_takes_are_offered() -> Outcome {
    let mut desk = Desk::open()?;
    let imported = [
        ("bird.png", "CompressedTexture2D"),
        ("flap.ogg", "AudioStreamOggVorbis"),
    ];
    for (file, class) in imported {
        let record = ["[remap]\n\ntype=\"", class, "\"\n"].concat();
        fs::write(desk.scratch.file(file), "")?;
        fs::write(desk.scratch.file(&[file, ".import"].concat()), record)?;
    }
    desk.read()?;
    let offered = |desk: &Desk, classes: &[&str]| -> Result<Vec<String>, &'static str> {
        let classes: Vec<String> = classes.iter().map(|held| (*held).to_owned()).collect();
        let files = desk.state()?.files_for(&classes).into_iter();
        Ok(files.map(|(path, _)| path.clone()).collect())
    };
    let pictures = ["Texture2D", "CompressedTexture2D"];
    assert_eq!(offered(&desk, &pictures)?, ["res://bird.png"]);
    let sounds = ["AudioStream", "AudioStreamOggVorbis"];
    assert_eq!(offered(&desk, &sounds)?, ["res://flap.ogg"]);
    // A property that names no class takes any file but the scene that is open.
    assert_eq!(
        offered(&desk, &[])?,
        ["res://bird.png", "res://flap.ogg", "res://part.tscn"]
    );
    Ok(())
}

#[test]
fn a_node_named_by_a_value_is_one_of_the_scene_and_a_child_of_an_instance_is_reset() -> Outcome {
    let mut desk = Desk::read_held()?;
    desk.property(Change::Open("remote_path".into()));
    desk.property(Change::Give(PropertyValue::Node("Gone".into())));
    assert!(desk.note().contains("no node"), "{}", desk.note());
    desk.property(Change::Give(PropertyValue::Node("A".into())));
    assert_eq!(desk.state()?.staged.len(), 1, "{}", desk.note());
    // A structural edit forgets what was read.
    desk.typed(Field::Class, "Node");
    desk.say(Msg::Add);
    assert!(desk.state()?.properties.read.is_none());
    desk.say(Msg::Select("Held/Inner".into()));
    desk.say(Msg::Inspect);
    let ticket = desk.asked()?;
    desk.say(Msg::Inspected(ticket, Ok(inspection("Held/Inner"))));
    desk.property(Change::Reset("visible".into()));
    // As `compose_scene` does, a property inside an instance is overridden.
    let reset = SceneEdit::Reset {
        node: "Held/Inner".into(),
        property: "visible".into(),
    };
    assert_eq!(desk.state()?.staged.last(), Some(&reset), "{}", desk.note());
    Ok(())
}

#[test]
fn reading_is_trusted_stopped_and_only_the_one_awaited_is_taken() -> Outcome {
    let mut desk = Desk::open()?;
    desk.say(Msg::Inspect);
    assert!(matches!(desk.state()?.stage, Stage::Idle));
    assert_eq!(desk.note(), SAFE_MODE);
    desk.trust()?;
    desk.say(Msg::Inspect);
    let first = desk.asked()?;
    let cancel = Arc::clone(&desk.studio.resources.composing.cancel);
    desk.say(Msg::Stop);
    assert!(cancel.load(Ordering::Acquire));
    desk.say(Msg::Inspected(first.clone(), Ok(inspection("."))));
    assert!(desk.state()?.inspection().is_none());
    desk.say(Msg::Inspect);
    let second = desk.asked()?;
    desk.say(Msg::Inspected(first, Ok(inspection("."))));
    assert_eq!(desk.asked()?, second);
    desk.say(Msg::Inspected(second, Err("The engine said no".into())));
    assert!(desk.note().contains("said no"));
    assert!(matches!(desk.state()?.stage, Stage::Idle));
    Ok(())
}

#[test]
fn the_panel_is_built_with_every_kind_of_property_open() -> Outcome {
    let mut desk = Desk::read_held()?;
    let built = |desk: &Desk| drop(Tree::new(desk.studio.view().as_widget()));
    for held in &inspection("Held").properties {
        desk.property(Change::Open(held.name.clone()));
        built(&desk);
    }
    desk.property(Change::Reset("z_index".into()));
    desk.property(Change::Filter("z_".into()));
    built(&desk);
    Ok(())
}
