//! Headless trials of the panel: the hierarchy, what is staged, and who may be answered. No
//! engine runs; what is spawned is dropped.

use super::flow::granted;
use super::{Field, Msg, Origin, Pick, Space, Stage, Ticket, listing};
use crate::storage::tests::Scratch;
use crate::studio::resource_tools::Msg as Tools;
use crate::studio::resource_tools::apply::Direction;
use crate::studio::trust::SAFE_MODE;
use crate::studio::{DockTab, Message, Studio};
use builder::{ComposeError, Composition, Proposal, Replace, SceneEdit};
use iced::advanced::widget::Tree;
use std::error::Error;
use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

mod properties;

type Outcome = Result<(), Box<dyn Error>>;

const PART: &str = "[gd_scene format=3 uid=\"uid://bpart\"]\n\n[node name=\"Part\" type=\"Node2D\"]\n\n[node name=\"Inner\" type=\"Node2D\" parent=\".\"]\n";
const TOP: &str = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" uid=\"uid://bpart\" path=\"res://old_place.tscn\" id=\"1\"]\n\n[node name=\"Top\" type=\"Node2D\"]\n\n[node name=\"A\" type=\"Node2D\" parent=\".\"]\n\n[node name=\"B\" type=\"Node3D\" parent=\".\"]\n\n[node name=\"Held\" parent=\".\" instance=ExtResource(\"1\")]\n\n[node name=\"Inner\" parent=\"Held\"]\nposition = Vector2(1, 1)\n";

struct Desk {
    studio: Studio,
    scratch: Scratch,
}

impl Desk {
    fn new() -> Result<Self, Box<dyn Error>> {
        let scratch = Scratch::new()?;
        fs::write(scratch.file("project.godot"), "config_version=5\n")?;
        fs::write(scratch.file("top.tscn"), TOP)?;
        fs::write(scratch.file("part.tscn"), PART)?;
        let mut studio = Studio::new().map_err(|error| error.message())?;
        studio.choose_project(Some(scratch.path().to_path_buf()));
        Ok(Self { studio, scratch })
    }

    /// The panel open on `top.tscn`.
    fn open() -> Result<Self, Box<dyn Error>> {
        let mut desk = Self::new()?;
        drop(desk.studio.update(Message::Dock(DockTab::Scene)));
        desk.read()?;
        desk.say(Msg::Scene(String::from("res://top.tscn")));
        Ok(desk)
    }

    /// Give the project a grant, an engine that runs nothing and a folder of state.
    fn trust(&mut self) -> Outcome {
        self.studio.build.store = Some(self.scratch.file("state").join("builds"));
        let engine = self.scratch.file("engine");
        fs::write(&engine, "not a program")?;
        self.studio.prefs.engine = Some(engine);
        self.studio.allow_project()?;
        Ok(())
    }

    fn say(&mut self, msg: Msg) {
        let msg = Message::ResourceTools(Tools::Compose(msg));
        drop(self.studio.update(msg));
    }

    /// Answer the reading that was asked for with what the folder holds now.
    fn read(&mut self) -> Outcome {
        let found = listing::read(self.scratch.path());
        let project = self.studio.resource_project().ok_or("no project")?;
        let operation = self.studio.resources.composing.reading;
        self.say(Msg::Read(operation, project, found.map(Arc::new)));
        Ok(())
    }

    fn unfolded(&self) -> Result<(Option<usize>, bool), &'static str> {
        let state = self.studio.composition().ok_or("not read")?;
        Ok((state.chosen(), state.unfolded))
    }

    fn typed(&mut self, field: Field, text: &str) {
        self.say(Msg::Type(field, text.to_owned()));
    }

    fn state(&self) -> Result<&super::State, &'static str> {
        self.studio.composition().ok_or("no composition")
    }

    fn places(&self) -> Result<Vec<String>, &'static str> {
        let tree = &self.state()?.tree;
        let rows = tree.rows().into_iter();
        Ok(rows.map(|(at, _)| tree.path(at)).collect())
    }

    fn note(&self) -> String {
        match self.state().ok().and_then(|held| held.note.as_ref()) {
            Some(note) => note.clone(),
            None => String::new(),
        }
    }

    fn ticket(&self) -> Result<Ticket, &'static str> {
        match &self.state()?.stage {
            Stage::Running(ticket) => Ok(ticket.clone()),
            _ => Err("nothing is asked"),
        }
    }
}

fn proposal() -> Arc<Proposal> {
    let mut proposal = Proposal::default();
    proposal.files.push(Replace {
        path: String::from("top.tscn"),
        before: TOP.into(),
        after: TOP.replace("\"A\"", "\"C\"").into(),
    });
    Arc::new(proposal)
}

#[test]
fn the_hierarchy_marks_instances_and_what_comes_from_them() -> Outcome {
    let desk = Desk::open()?;
    assert_eq!(desk.places()?, [".", "A", "B", "Held", "Held/Inner"]);
    let tree = &desk.state()?.tree;
    let held = tree
        .find("Held")
        .and_then(|at| tree.node(at))
        .ok_or("Held")?;
    // The instanced scene is found by its identity, not by the place written.
    assert_eq!(held.origin, Origin::Instance("res://part.tscn".into()));
    assert_eq!(held.class, "Node2D");
    let inner = tree.find("Held/Inner").and_then(|at| tree.node(at));
    assert_eq!(inner.map(|node| &node.origin), Some(&Origin::Within));
    Ok(())
}

#[test]
fn a_node_row_unfolds_on_the_node_it_chooses_and_folds_again() -> Outcome {
    let mut desk = Desk::open()?;
    let at = |desk: &Desk, path| desk.studio.composition()?.tree.find(path);
    desk.say(Msg::Unfold("A".into()));
    assert_eq!(desk.unfolded()?, (at(&desk, "A"), true));
    desk.typed(Field::Position, "1, 2");
    desk.say(Msg::Unfold("A".into()));
    assert_eq!(desk.unfolded()?, (at(&desk, "A"), false));
    assert_eq!(desk.state()?.typed.position, "1, 2");
    desk.say(Msg::Unfold("A".into()));
    desk.say(Msg::Select("B".into()));
    assert_eq!(desk.unfolded()?, (at(&desk, "B"), false));
    // Running a tool from the row leaves it folded.
    desk.say(Msg::Unfold("B".into()));
    drop(
        desk.studio
            .update(Message::ResourceTools(Tools::Run { tool: 0, on: None })),
    );
    assert_eq!(desk.unfolded()?, (at(&desk, "B"), false));
    Ok(())
}

#[test]
fn a_tool_is_run_only_on_a_node_that_the_scene_on_disk_has_at_that_place() -> Outcome {
    let mut desk = Desk::open()?;
    let on = |path: &str| (String::from("res://top.tscn"), String::from(path));
    assert_eq!(desk.state()?.runnable("Held/Inner"), Ok(on("Held/Inner")));
    // A step to a node changed inside an instance is shown and written nowhere.
    let deeper = [TOP, "\n[node name=\"Hand\" parent=\"Held/Arm\"]\n"].concat();
    fs::write(desk.scratch.file("top.tscn"), deeper)?;
    desk.read()?;
    assert!(desk.places()?.contains(&String::from("Held/Arm")));
    assert!(desk.state()?.runnable("Held/Arm").is_err());
    // With edits staged a place of the hierarchy may name another node of the file.
    desk.say(Msg::Select("B".into()));
    desk.say(Msg::Remove);
    assert_eq!(desk.state()?.staged.len(), 1);
    assert!(desk.state()?.runnable("A").is_err());
    desk.say(Msg::Discard);
    assert_eq!(desk.state()?.runnable("A"), Ok(on("A")));
    Ok(())
}

#[test]
fn each_button_stages_the_edit_it_says_on_what_the_ones_before_left() -> Outcome {
    let mut desk = Desk::open()?;
    desk.typed(Field::Class, "Sprite2D");
    desk.say(Msg::Add);
    desk.say(Msg::Select(".".into()));
    desk.say(Msg::Instance("res://part.tscn".into()));
    desk.typed(Field::Rename, "Piece");
    desk.say(Msg::Rename);
    desk.say(Msg::Reparent("A".into()));
    desk.say(Msg::Select("A".into()));
    desk.say(Msg::Shift(false));
    desk.typed(Field::Position, "1, 2");
    desk.typed(Field::Rotation, "90");
    desk.say(Msg::Transform);
    desk.say(Msg::Select("B".into()));
    assert_eq!(desk.state()?.space(), Space::Three);
    desk.typed(Field::Scale, "2, 2, 2");
    desk.say(Msg::Transform);
    desk.say(Msg::Remove);
    let text = String::from;
    let staged = [
        SceneEdit::Add {
            parent: text("."),
            name: text("Sprite2D"),
            class: text("Sprite2D"),
        },
        SceneEdit::Instance {
            parent: text("."),
            name: text("part"),
            scene: text("res://part.tscn"),
        },
        SceneEdit::Rename {
            node: text("part"),
            name: text("Piece"),
        },
        SceneEdit::Reparent {
            node: text("Piece"),
            parent: text("A"),
        },
        SceneEdit::Reorder {
            node: text("A"),
            index: 1,
        },
        SceneEdit::Transform2D {
            node: text("A"),
            position: Some([1.0, 2.0]),
            rotation: Some(90_f64.to_radians()),
            scale: None,
            skew: None,
        },
        SceneEdit::Transform3D {
            node: text("B"),
            position: None,
            rotation: None,
            scale: Some([2.0, 2.0, 2.0]),
        },
        SceneEdit::Remove { node: text("B") },
    ];
    assert_eq!(desk.state()?.staged, staged, "{}", desk.note());
    assert_eq!(
        desk.places()?,
        [".", "A", "A/Piece", "Held", "Held/Inner", "Sprite2D"]
    );
    // Another scene is not chosen over staged edits, and they come back one by one.
    desk.say(Msg::Scene("res://part.tscn".into()));
    assert_eq!(desk.state()?.scene.as_deref(), Some("res://top.tscn"));
    desk.say(Msg::Unstage);
    assert!(desk.places()?.contains(&"B".into()));
    desk.say(Msg::Discard);
    assert!(desk.state()?.staged.is_empty());
    assert_eq!(desk.places()?, [".", "A", "B", "Held", "Held/Inner"]);
    Ok(())
}

#[test]
fn what_cannot_be_staged_is_said_and_left_out() -> Outcome {
    let mut desk = Desk::open()?;
    let mut refused = |msg: Msg, select: &str, words: &str| -> Outcome {
        desk.say(Msg::Select(select.into()));
        desk.say(msg);
        assert!(desk.note().contains(words), "{words}: {}", desk.note());
        assert!(desk.state()?.staged.is_empty());
        Ok(())
    };
    refused(Msg::Remove, ".", "root of a scene")?;
    refused(Msg::Add, "A", "class of the new node")?;
    refused(Msg::Reparent("A".into()), "A", "cannot go under itself")?;
    refused(Msg::Remove, "Held/Inner", "instanced scene")?;
    refused(Msg::Rename, "A", "already called")?;
    refused(Msg::Transform, "A", "at least one value")?;
    desk.typed(Field::Rename, "B");
    desk.say(Msg::Rename);
    assert!(desk.note().contains("already a node"), "{}", desk.note());
    desk.typed(Field::Position, "1, two");
    desk.say(Msg::Transform);
    assert!(desk.note().contains("two numbers"), "{}", desk.note());
    // The engine counts children of an instance that are not listed.
    let tree = &desk.state()?.tree;
    let inner = tree.find("Held/Inner").ok_or("Inner")?;
    assert_eq!(tree.standing(inner), None);
    Ok(())
}

#[test]
fn the_panel_is_built_in_every_state_it_has() -> Outcome {
    let built = |desk: &Desk| drop(Tree::new(desk.studio.view().as_widget()));
    let mut desk = Desk::new()?;
    drop(desk.studio.update(Message::Dock(DockTab::Scene)));
    built(&desk);
    desk.read()?;
    desk.say(Msg::Pick(Pick::Scene));
    built(&desk);
    desk.say(Msg::Scene("res://top.tscn".into()));
    for node in [".", "A", "B", "Held/Inner"] {
        desk.say(Msg::Select(node.into()));
        built(&desk);
    }
    desk.say(Msg::Select("A".into()));
    for list in [Pick::Instance, Pick::Parent] {
        desk.say(Msg::Pick(list));
        built(&desk);
    }
    desk.trust()?;
    desk.typed(Field::Class, "Node");
    desk.say(Msg::Add);
    desk.say(Msg::Preview);
    built(&desk);
    let ticket = desk.ticket()?;
    desk.say(Msg::Previewed(ticket, Ok(proposal())));
    built(&desk);
    Ok(())
}

#[test]
fn an_untrusted_project_is_not_given_to_the_engine() -> Outcome {
    let mut desk = Desk::open()?;
    desk.typed(Field::Class, "Node");
    desk.say(Msg::Add);
    desk.say(Msg::Preview);
    assert!(matches!(desk.state()?.stage, Stage::Idle));
    assert_eq!(desk.note(), SAFE_MODE);
    // The worker asks the grant again, before the engine.
    desk.trust()?;
    let warrant = desk.studio.warrant().ok_or("no warrant")?;
    desk.studio.withhold(true);
    let warrant_now = desk.studio.warrant().ok_or("no warrant")?;
    let request = Composition {
        root: desk.scratch.path(),
        engine: None,
        project: desk.scratch.path(),
        scene: "res://top.tscn",
        edits: &[],
    };
    let cancel = AtomicBool::new(false);
    let refused = granted(Some(&warrant_now), &request, &cancel).err();
    assert_eq!(refused, Some(ComposeError::Failed(SAFE_MODE.into())));
    drop(warrant);
    Ok(())
}

#[test]
fn a_preview_is_stopped_and_only_the_one_awaited_is_taken() -> Outcome {
    let mut desk = Desk::open()?;
    desk.trust()?;
    desk.typed(Field::Class, "Node");
    desk.say(Msg::Add);
    desk.say(Msg::Preview);
    let first = desk.ticket()?;
    let cancel = Arc::clone(&desk.studio.resources.composing.cancel);
    desk.say(Msg::Stop);
    assert!(cancel.load(Ordering::Acquire));
    desk.say(Msg::Previewed(first.clone(), Ok(proposal())));
    assert!(matches!(desk.state()?.stage, Stage::Idle));
    desk.say(Msg::Preview);
    let second = desk.ticket()?;
    desk.say(Msg::Previewed(first, Ok(proposal())));
    assert_eq!(desk.ticket()?, second);
    desk.say(Msg::Previewed(
        second,
        Err("No node can be made of Node".into()),
    ));
    assert!(desk.note().contains("can be made"));
    desk.say(Msg::Preview);
    let third = desk.ticket()?;
    desk.say(Msg::Previewed(third, Ok(proposal())));
    assert!(matches!(desk.state()?.stage, Stage::Proposed(..)));
    // What was proposed was for the edits as they were.
    desk.say(Msg::Unstage);
    assert!(matches!(desk.state()?.stage, Stage::Idle));
    desk.say(Msg::Apply);
    assert!(!desk.studio.resources.busy);
    Ok(())
}

#[test]
fn what_was_previewed_is_applied_once_and_can_be_undone() -> Outcome {
    let mut desk = Desk::open()?;
    desk.trust()?;
    desk.typed(Field::Class, "Node");
    desk.say(Msg::Add);
    desk.say(Msg::Preview);
    let ticket = desk.ticket()?;
    desk.say(Msg::Previewed(ticket, Ok(proposal())));
    desk.say(Msg::Apply);
    let held = desk
        .studio
        .pending_batch
        .as_ref()
        .ok_or("nothing written")?;
    let operation = held.operation;
    let (change, direction) = held.batch.as_ref().ok_or("no batch")?;
    assert_eq!(*direction, Direction::Forward);
    assert_eq!(change.name, "Scene changes");
    assert_eq!(change.batch.files, proposal().files);
    // The write has a thread of its own: it has to land before the file is put back.
    let end = Instant::now() + Duration::from_secs(30);
    while !fs::read_to_string(desk.scratch.file("top.tscn"))?.contains("\"C\"") {
        assert!(Instant::now() < end, "the write did not arrive");
        std::thread::sleep(Duration::from_millis(1));
    }
    // Nothing that comes while it is written changes what is awaited.
    desk.say(Msg::Apply);
    desk.say(Msg::Add);
    desk.say(Msg::Stop);
    desk.say(Msg::Discard);
    fs::write(desk.scratch.file("top.tscn"), TOP.replace("\"A\"", "\"C\""))?;
    desk.say(Msg::Refresh);
    desk.read()?;
    assert_eq!(desk.state()?.staged.len(), 1);
    assert!(matches!(desk.state()?.stage, Stage::Applying(held) if held == operation));
    fs::write(desk.scratch.file("top.tscn"), TOP)?;
    drop(desk.studio.update(Message::ResourceTools(Tools::Applied(
        operation,
        Ok(()),
        Ok(()),
    ))));
    assert!(desk.state()?.staged.is_empty());
    assert!(desk.studio.resources.can_undo());
    desk.read()?;
    assert_eq!(desk.places()?, [".", "A", "B", "Held", "Held/Inner"]);
    drop(desk.studio.update(Message::ResourceTools(Tools::Undo)));
    let held = desk
        .studio
        .pending_batch
        .as_ref()
        .ok_or("nothing written")?;
    let direction = held.batch.as_ref().map(|held| held.1);
    assert_eq!(direction, Some(Direction::Undo));
    Ok(())
}

#[test]
fn staged_edits_that_no_longer_fit_go_and_another_project_takes_them_all() -> Outcome {
    let mut desk = Desk::open()?;
    desk.typed(Field::Class, "Node");
    desk.say(Msg::Add);
    desk.say(Msg::Select("A".into()));
    desk.say(Msg::Remove);
    let without = TOP.replace("[node name=\"A\" type=\"Node2D\" parent=\".\"]\n\n", "");
    fs::write(desk.scratch.file("top.tscn"), without)?;
    desk.say(Msg::Refresh);
    desk.read()?;
    assert_eq!(desk.state()?.staged.len(), 1);
    assert!(desk.note().contains("no longer fit"), "{}", desk.note());
    let cancel = Arc::clone(&desk.studio.resources.composing.cancel);
    desk.studio.choose_project(None);
    assert!(cancel.load(Ordering::Acquire));
    assert!(desk.studio.composition().is_none());
    Ok(())
}
