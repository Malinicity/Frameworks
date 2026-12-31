//! The edits the machine interface has, asked for in the window: each stages the same edit
//! the interface reads, and a scene that inherits another is made by its `create_scene`.

use super::{Desk, Field, Msg, Outcome, SceneEdit};
use crate::studio::Message;
use crate::studio::resource_tools::Msg as Tools;
use crate::studio::resource_tools::compose::{Asked, Heir};
use builder::{Call, Calls, Clip, Looping, Origin, PropertyValue, Track};
use std::fs;
use std::time::{Duration, Instant};
use visual::authoring::Refactor;
use visual::graph::{DataType, Literal};
use visual::semantic::Scope;

const HEIR: &str = "res://levels/heir.tscn";

fn note(desk: &Desk) -> Result<String, &'static str> {
    Ok(desk.state()?.note.iter().cloned().collect())
}

fn waited(done: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < end, "the write did not arrive");
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn an_imported_model_is_offered_to_instance_and_not_to_compose() -> Outcome {
    let desk = Desk::new()?;
    fs::write(desk.scratch.file("hero.glb"), "model")?;
    let record = "[remap]\n\nimporter=\"scene\"\ntype=\"PackedScene\"\n";
    fs::write(desk.scratch.file("hero.glb.import"), record)?;
    let found = super::listing::read(desk.scratch.path())?;
    let offered: Vec<&str> = found.instanced().map(|held| held.path.as_str()).collect();
    assert!(offered.contains(&"res://hero.glb"), "{offered:?}");
    assert!(offered.contains(&"res://part.tscn"), "{offered:?}");
    assert_eq!(found.class_of("res://hero.glb"), "Node3D");
    assert!(
        found
            .scenes
            .iter()
            .all(|held| held.path != "res://hero.glb"),
        "a model is not composed"
    );
    Ok(())
}

#[test]
fn a_node_changes_type_and_the_change_is_taken_back() -> Outcome {
    let mut desk = Desk::open()?;
    desk.say(Msg::Select("A".into()));
    desk.say(Msg::Retype);
    assert!(note(&desk)?.contains("class"), "{}", note(&desk)?);
    desk.typed(Field::Retype, "Node2D");
    desk.say(Msg::Retype);
    assert!(note(&desk)?.contains("already"), "{}", note(&desk)?);
    assert!(desk.state()?.staged.is_empty());

    desk.typed(Field::Retype, "Sprite2D");
    desk.say(Msg::Retype);
    let asked = SceneEdit::ChangeClass {
        node: "A".into(),
        class: "Sprite2D".into(),
    };
    assert_eq!(desk.state()?.staged, [asked]);
    let class = |desk: &Desk| -> Result<String, &'static str> {
        let state = desk.state()?;
        let node = state.chosen().and_then(|at| state.tree.node(at));
        Ok(node.ok_or("no node")?.class.clone())
    };
    assert_eq!(class(&desk)?, "Sprite2D");
    desk.say(Msg::Unstage);
    assert_eq!(class(&desk)?, "Node2D");
    Ok(())
}

#[test]
fn an_instance_is_made_local_from_its_menu() -> Outcome {
    let mut desk = Desk::open()?;
    let menu = |desk: &Desk| -> Result<Vec<&'static str>, &'static str> {
        let state = desk.state()?;
        let at = state.chosen().ok_or("no node")?;
        Ok(state.menu(at).into_iter().map(|(label, _)| label).collect())
    };
    assert_eq!(menu(&desk)?, ["New inherited scene…"]);
    desk.say(Msg::Select("A".into()));
    assert!(menu(&desk)?.is_empty());
    desk.say(Msg::Select("Held".into()));
    assert_eq!(menu(&desk)?, ["Make local"]);
    desk.say(Msg::MakeLocal);
    let asked = SceneEdit::MakeLocal {
        node: "Held".into(),
    };
    assert_eq!(desk.state()?.staged, [asked]);
    // What was written in the instance is of this scene by then.
    desk.say(Msg::Select("Held/Inner".into()));
    desk.say(Msg::Remove);
    assert_eq!(desk.state()?.staged.len(), 2, "{}", note(&desk)?);
    Ok(())
}

#[test]
fn an_inheritance_is_cleared_from_the_menu_of_the_root() -> Outcome {
    let mut desk = Desk::open()?;
    desk.say(Msg::ClearInheritance);
    assert!(
        note(&desk)?.contains("inherits no other"),
        "{}",
        note(&desk)?
    );
    assert!(desk.state()?.staged.is_empty());

    let heir = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" \
                path=\"res://top.tscn\" id=\"1\"]\n\n[node name=\"Heir\" \
                instance=ExtResource(\"1\")]\n";
    fs::write(desk.scratch.file("heir.tscn"), heir)?;
    desk.read()?;
    desk.say(Msg::Scene("res://heir.tscn".into()));
    let origin = |desk: &Desk, path: &str| -> Result<Origin, &'static str> {
        let tree = &desk.state()?.tree;
        let node = tree.find(path).and_then(|at| tree.node(at));
        Ok(node.ok_or("no node")?.origin.clone())
    };
    let base = || Origin::Inherited("res://top.tscn".into());
    assert_eq!(origin(&desk, "Held/Inner")?, base());
    let state = desk.state()?;
    let menu = state.chosen().map(|at| state.menu(at));
    let labels: Vec<&str> = menu.into_iter().flatten().map(|(label, _)| label).collect();
    assert_eq!(labels, ["New inherited scene…", "Clear inheritance"]);

    desk.say(Msg::ClearInheritance);
    assert_eq!(desk.state()?.staged, [SceneEdit::ClearInheritance]);
    // Each node is what the scene it was inherited from writes: an instance stays one.
    let instance = Origin::Instance("res://part.tscn".into());
    for (path, written) in [
        (".", Origin::Here),
        ("A", Origin::Here),
        ("Held", instance),
        ("Held/Inner", Origin::Within),
    ] {
        assert_eq!(origin(&desk, path)?, written, "{path}");
    }
    desk.say(Msg::Select("A".into()));
    desk.say(Msg::Remove);
    assert_eq!(desk.state()?.staged.len(), 2, "{}", note(&desk)?);
    desk.say(Msg::Discard);
    assert_eq!(origin(&desk, "A")?, base());
    Ok(())
}

#[test]
fn clips_are_copied_and_renamed() -> Outcome {
    let mut desk = Desk::open()?;
    desk.say(Msg::Select("A".into()));
    desk.typed(Field::Source, "Nope");
    desk.say(Msg::CopyClips);
    assert!(note(&desk)?.contains("Nope"), "{}", note(&desk)?);
    // A player inside an instance is not listed, and the engine finds it.
    desk.typed(Field::Source, "Held/Model/Player");
    desk.say(Msg::CopyClips);
    let copied = SceneEdit::CopyAnimations {
        from: "Held/Model/Player".into(),
        node: "A".into(),
    };
    assert_eq!(desk.state()?.staged, [copied], "{}", note(&desk)?);

    desk.say(Msg::RenameClip);
    assert!(note(&desk)?.contains("clip"), "{}", note(&desk)?);
    desk.typed(Field::Clip, "idle");
    desk.typed(Field::Renamed, "rest");
    desk.say(Msg::RenameClip);
    let renamed = SceneEdit::RenameAnimation {
        node: "A".into(),
        animation: "idle".into(),
        name: "rest".into(),
    };
    assert_eq!(desk.state()?.staged.last(), Some(&renamed));
    Ok(())
}

#[test]
fn a_clip_of_two_tracks_is_keyed() -> Outcome {
    let mut desk = Desk::open()?;
    desk.say(Msg::Select("A".into()));
    desk.typed(Field::Clip, "death");
    desk.typed(Field::Length, "1.2");
    desk.say(Msg::Loop(Looping::PingPong));
    desk.say(Msg::Key);
    assert!(note(&desk)?.contains("track"), "{}", note(&desk)?);

    desk.typed(Field::Track, "B");
    desk.typed(Field::Property, "rotation");
    desk.typed(Field::Keys, "0 = 1");
    desk.say(Msg::AddTrack);
    assert!(note(&desk)?.contains("time: value"), "{}", note(&desk)?);
    assert!(desk.state()?.tracks.is_empty());
    desk.typed(Field::Keys, "0: 0, 0, 0; 1.2: 1.57, 0, 0");
    desk.say(Msg::AddTrack);
    assert_eq!(desk.state()?.tracks.len(), 1, "{}", note(&desk)?);
    desk.typed(Field::Track, "Held/Skeleton");
    desk.typed(Field::Bone, "Hips");
    desk.typed(Field::Property, "position");
    desk.typed(Field::Keys, "0: 0, 1, 0; 0.5: true; 1: 2; 1.2: 2.5");
    desk.say(Msg::Key);

    let numbers = |held: [f64; 3]| PropertyValue::Numbers(held.to_vec());
    let turned = Track {
        node: "B".into(),
        bone: None,
        property: "rotation".into(),
        keys: vec![
            (0.0, numbers([0.0, 0.0, 0.0])),
            (1.2, numbers([1.57, 0.0, 0.0])),
        ],
    };
    let hips = Track {
        node: "Held/Skeleton".into(),
        bone: Some("Hips".into()),
        property: "position".into(),
        keys: vec![
            (0.0, numbers([0.0, 1.0, 0.0])),
            (0.5, PropertyValue::Bool(true)),
            (1.0, PropertyValue::Int(2)),
            (1.2, PropertyValue::Float(2.5)),
        ],
    };
    let keyed = SceneEdit::Key(Clip {
        player: "A".into(),
        name: "death".into(),
        length: Some(1.2),
        looping: Some(Looping::PingPong),
        tracks: vec![turned, hips],
        calls: Vec::new(),
        keep: false,
    });
    assert_eq!(desk.state()?.staged, [keyed], "{}", note(&desk)?);
    assert!(desk.state()?.tracks.is_empty());
    Ok(())
}

#[test]
fn calls_are_added_to_a_clip_that_keeps_its_tracks() -> Outcome {
    let mut desk = Desk::open()?;
    desk.say(Msg::Select("A".into()));
    desk.typed(Field::Clip, "attack");
    desk.say(Msg::KeepTracks(true));
    desk.typed(Field::Track, "B");
    desk.typed(Field::Method, "strike");
    desk.typed(Field::Keys, "0.4: 1 | 0, 1, 0; 0.6:");
    desk.say(Msg::Key);
    let call = |time, arguments| Call {
        time,
        method: "strike".into(),
        arguments,
    };
    let arguments = vec![
        PropertyValue::Int(1),
        PropertyValue::Numbers(vec![0.0, 1.0, 0.0]),
    ];
    let keyed = SceneEdit::Key(Clip {
        player: "A".into(),
        name: "attack".into(),
        length: None,
        looping: None,
        tracks: Vec::new(),
        calls: vec![Calls {
            node: "B".into(),
            calls: vec![call(0.4, arguments), call(0.6, Vec::new())],
        }],
        keep: true,
    });
    assert_eq!(desk.state()?.staged, [keyed], "{}", note(&desk)?);
    Ok(())
}

#[test]
fn an_inherited_node_is_refused_what_the_engine_refuses_it() -> Outcome {
    let mut desk = Desk::open()?;
    let kid = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" uid=\"uid://bpart\" path=\"res://part.tscn\" id=\"1\"]\n\n[node name=\"Kid\" instance=ExtResource(\"1\")]\n";
    fs::write(desk.scratch.file("kid.tscn"), kid)?;
    desk.say(Msg::Refresh);
    desk.read()?;
    desk.say(Msg::Scene("res://kid.tscn".into()));
    desk.say(Msg::Select("Inner".into()));
    desk.typed(Field::Retype, "Sprite2D");
    for asked in [Msg::Remove, Msg::Retype] {
        desk.say(asked);
        assert!(note(&desk)?.contains("inherited"), "{}", note(&desk)?);
        assert!(desk.state()?.staged.is_empty());
    }
    // A node of its own may still go under one.
    desk.typed(Field::Class, "Node2D");
    desk.typed(Field::Child, "Mine");
    desk.say(Msg::Add);
    assert_eq!(desk.state()?.staged.len(), 1, "{}", note(&desk)?);
    Ok(())
}

/// The form of an inherited scene, filled for `HEIR`.
fn filled(desk: &mut Desk) {
    desk.say(Msg::Heir(Heir::Open));
    desk.say(Msg::Heir(Heir::Path(HEIR.into())));
    desk.say(Msg::Heir(Heir::Name("Heir".into())));
}

#[test]
fn an_inherited_scene_is_previewed_made_undone_and_redone() -> Outcome {
    let mut desk = Desk::open()?;
    desk.trust()?;
    desk.read()?;
    let file = desk.scratch.file("levels").join("heir.tscn");
    let asked = Asked {
        base: "res://top.tscn".into(),
        scene: HEIR.into(),
        name: "Heir".into(),
    };
    // What the interface says of it is what the window says.
    let project = desk.studio.resource_project().ok_or("no project")?;
    asked.ask(&project, true)?;
    assert!(!file.exists());
    let taken = Asked {
        scene: "res://part.tscn".into(),
        ..asked.clone()
    };
    let why = taken.ask(&project, true).err().ok_or("not refused")?;
    assert!(why.contains("already there"), "{why}");

    filled(&mut desk);
    desk.say(Msg::Heir(Heir::Create));
    assert!(
        desk.studio.pending_batch.is_none(),
        "made without a preview"
    );
    desk.say(Msg::Heir(Heir::Preview));
    desk.say(Msg::Heir(Heir::Previewed(
        asked.clone(),
        Err("in the way".into()),
    )));
    assert_eq!(note(&desk)?, "in the way");
    desk.say(Msg::Heir(Heir::Preview));
    desk.say(Msg::Heir(Heir::Previewed(asked.clone(), Ok(()))));

    desk.say(Msg::Heir(Heir::Create));
    let operation = desk.studio.pending_batch.as_ref().ok_or("not asked")?;
    let operation = operation.operation;
    waited(|| fs::read_to_string(&file).is_ok_and(|held| held.contains("instance=")));
    let written = fs::read(&file)?;
    let made = Heir::Created(operation, asked, Ok(written.clone()));
    desk.say(Msg::Heir(made));
    assert_eq!(desk.state()?.scene.as_deref(), Some(HEIR));
    assert!(desk.studio.resources.can_undo());

    for (step, there) in [(Tools::Undo, false), (Tools::Redo, true)] {
        drop(desk.studio.update(Message::ResourceTools(step)));
        let held = desk.studio.pending_batch.as_ref().ok_or("not replayed")?;
        let operation = held.operation;
        waited(|| file.exists() == there);
        let applied = Tools::Applied(operation, Ok(()), Ok(()));
        drop(desk.studio.update(Message::ResourceTools(applied)));
    }
    assert_eq!(fs::read(&file)?, written);
    assert!(desk.studio.resources.can_undo());
    Ok(())
}

#[test]
fn a_made_scene_that_another_uses_is_not_taken_back() -> Outcome {
    let desk = Desk::open()?;
    let file = desk.scratch.file("heir.tscn");
    let as_made = "[gd_scene format=3]\n\n[node name=\"Heir\" type=\"Node2D\"]\n";
    fs::write(&file, as_made)?;
    let other = "[gd_scene format=3]\n\n\
        [ext_resource type=\"PackedScene\" path=\"res://heir.tscn\" id=\"1\"]\n\n\
        [node name=\"User\" instance=ExtResource(\"1\")]\n";
    fs::write(desk.scratch.file("user.tscn"), other)?;
    let made = made_heir(&desk, as_made.into())?;
    let why = made.replay(false).err().ok_or("taken back")?;
    assert!(why.contains("res://user.tscn"), "{why}");
    assert_eq!(fs::read_to_string(&file)?, as_made);
    // With nothing naming it any more, it is taken back.
    fs::remove_file(desk.scratch.file("user.tscn"))?;
    made.replay(false)?;
    assert!(!file.exists());
    Ok(())
}

#[test]
fn a_made_scene_that_unsaved_work_names_is_not_taken_back() -> Outcome {
    let mut desk = Desk::open()?;
    let made = made_heir(&desk, Vec::new())?;
    assert_eq!(desk.studio.made_named_open(&made), None);
    let constant = Refactor::CreateVariable {
        scope: Scope::Member,
        ty: DataType::Text,
    };
    let id = desk.studio.refactor(&constant, "Declared");
    let id = id.ok_or("not declared")?;
    let value = Literal::Text("res://heir.tscn".into());
    let held = Refactor::SetDefault { id, value };
    desk.studio.refactor(&held, "Default changed");
    let why = desk.studio.made_named_open(&made).ok_or("taken back")?;
    assert!(why.contains("res://heir.tscn"), "{why}");
    Ok(())
}

/// The record of a scene `heir.tscn` made with `bytes`.
fn made_heir(desk: &Desk, bytes: Vec<u8>) -> Result<super::super::Made, &'static str> {
    let project = desk.studio.resource_project().ok_or("no project")?;
    let asked = Asked {
        base: "res://top.tscn".into(),
        scene: "res://heir.tscn".into(),
        name: "Heir".into(),
    };
    Ok(super::super::Made::new(project, &asked, bytes))
}

#[test]
fn a_made_scene_that_was_changed_since_is_not_taken_back() -> Outcome {
    let desk = Desk::open()?;
    let file = desk.scratch.file("heir.tscn");
    fs::write(&file, "another")?;
    let made = made_heir(&desk, b"as made".to_vec())?;
    let why = made.replay(false).err().ok_or("taken back")?;
    assert!(why.contains("changed"), "{why}");
    assert_eq!(fs::read_to_string(&file)?, "another");
    let why = made.replay(true).err().ok_or("written over")?;
    assert_eq!(fs::read_to_string(&file)?, "another", "{why}");
    Ok(())
}
