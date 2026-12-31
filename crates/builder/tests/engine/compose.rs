//! Composing a scene: the engine changes a copy, the proposal is published by writing exactly its
//! bytes, and the scene read back holds the change. A refusal leaves every file as it was.

use crate::support::{Made, Outcome};
use crate::{launch, repository};
use builder::{ComposeError, Composition, Proposal, Refusal, SceneEdit, Scenes, compose};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

#[path = "compose_built.rs"]
mod built;
#[path = "compose_gaps.rs"]
mod gaps;
#[path = "compose_outline.rs"]
mod outline;
#[path = "compose_properties.rs"]
mod properties;

const PART: &str = "[gd_scene format=3 uid=\"uid://bcompose1part\"]\n\n[node name=\"Part\" type=\"Node2D\"]\n\n[node name=\"Inner\" type=\"Node2D\" parent=\".\"]\n";
const TOP: &str = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" uid=\"uid://bcompose1part\" path=\"res://part.tscn\" id=\"1\"]\n\n[node name=\"Top\" type=\"Node2D\"]\n\n[node name=\"A\" type=\"Node2D\" parent=\".\"]\n\n[node name=\"Deep\" type=\"Node2D\" parent=\"A\"]\n\n[node name=\"B\" type=\"Node2D\" parent=\".\"]\n\n[node name=\"Aimed\" type=\"Node2D\" parent=\".\"]\n\n[node name=\"Follow\" type=\"RemoteTransform2D\" parent=\".\"]\nremote_path = NodePath(\"../Aimed\")\n\n[node name=\"Heard\" type=\"Node2D\" parent=\".\"]\n\n[node name=\"Held\" parent=\".\" instance=ExtResource(\"1\")]\n\n[connection signal=\"visibility_changed\" from=\"Heard\" to=\"B\" method=\"queue_redraw\"]\n";
const HEIR: &str = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" uid=\"uid://bcompose1part\" path=\"res://part.tscn\" id=\"1\"]\n\n[node name=\"Heir\" instance=ExtResource(\"1\")]\n\n[node name=\"Own\" type=\"Node2D\" parent=\".\"]\n";
const BASE: &str = "[gd_scene format=3 uid=\"uid://bcompose1base\"]\n\n[node name=\"Base\" type=\"Node2D\"]\n\n[node name=\"Named\" type=\"Node2D\" parent=\".\"]\n\n[node name=\"Free\" type=\"Node2D\" parent=\".\"]\n";
const USER: &str = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" uid=\"uid://bcompose1base\" path=\"res://base.tscn\" id=\"1\"]\n\n[node name=\"User\" type=\"Node2D\"]\n\n[node name=\"Based\" parent=\".\" instance=ExtResource(\"1\")]\n\n[node name=\"Named\" parent=\"Based\"]\nposition = Vector2(3, 3)\n";
const SPACE: &str = "[gd_scene format=3]\n\n[node name=\"Space\" type=\"Node3D\"]\n\n[node name=\"Box\" type=\"Node3D\" parent=\".\"]\n";

const PLAYED: &str = "[gd_scene format=3]\n\n[sub_resource type=\"Animation\" id=\"a\"]\ntracks/0/type = \"value\"\ntracks/0/enabled = true\ntracks/0/path = NodePath(\"Shown:position\")\ntracks/0/interp = 1\ntracks/0/keys = {\n\"times\": PackedFloat32Array(0),\n\"transitions\": PackedFloat32Array(1),\n\"update\": 0,\n\"values\": [Vector2(0, 0)]\n}\n\n[sub_resource type=\"AnimationLibrary\" id=\"b\"]\n_data = {\n&\"move\": SubResource(\"a\")\n}\n\n[node name=\"Anim\" type=\"Node2D\"]\n\n[node name=\"Shown\" type=\"Node2D\" parent=\".\"]\n\n[node name=\"Player\" type=\"AnimationPlayer\" parent=\".\"]\nlibraries/ = SubResource(\"b\")\n\n[node name=\"Idle\" type=\"AnimationPlayer\" parent=\".\"]\n\n[node name=\"Box\" type=\"Node\" parent=\".\"]\n";
const ODD: &str = "[gd_scene format=3]\n\n[node name=\"Odd\" type=\"Node\"]\n\n[node name=\"Lost\" type=\"NoSuchClass\" parent=\".\"]\n";

const FILES: [(&str, &str); 8] = [
    ("played.tscn", PLAYED),
    ("odd.tscn", ODD),
    ("part.tscn", PART),
    ("top.tscn", TOP),
    ("heir.tscn", HEIR),
    ("base.tscn", BASE),
    ("user.tscn", USER),
    ("space.tscn", SPACE),
];

struct Game {
    project: PathBuf,
    state: PathBuf,
    engine: PathBuf,
}

impl Game {
    fn new(name: &str) -> Made<Self> {
        let project = repository().join(["target/game-project-", name].concat());
        launch::clear(&project)?;
        fs::create_dir_all(&project)?;
        fs::write(
            project.join("project.godot"),
            "config_version=5\n\n[application]\n\nconfig/name=\"compose\"\n",
        )?;
        for (file, text) in FILES {
            fs::write(project.join(file), text)?;
        }
        Ok(Self {
            project,
            state: repository().join(["target/game-project-", name, "-state"].concat()),
            engine: launch::godot()?,
        })
    }

    fn compose(&self, scene: &str, edits: &[SceneEdit]) -> Result<Proposal, ComposeError> {
        let request = Composition {
            root: &self.state,
            engine: Some(&self.engine),
            project: &self.project,
            scene,
            edits,
        };
        compose(&request, &AtomicBool::new(false))
    }

    /// Write exactly what was proposed, as the application does.
    fn publish(&self, proposal: &Proposal) -> Made<String> {
        proposal.unchanged(&self.project)?;
        let file = proposal.files.first().ok_or("nothing proposed")?;
        assert_eq!(proposal.files.len(), 1);
        assert_eq!(fs::read(self.project.join(&file.path))?, file.before);
        fs::write(self.project.join(&file.path), &file.after)?;
        Ok(String::from_utf8(file.after.clone())?)
    }

    /// The nodes of a scene, as they are read back from its file.
    fn nodes(&self, scene: &str) -> Made<Vec<(String, String)>> {
        let read = Scenes::read(&self.project, &AtomicBool::new(false))?;
        let asset = read.assets().into_iter().find(|held| held.path == scene);
        let nodes = asset.ok_or("the scene is not read")?.nodes.into_iter();
        Ok(nodes
            .map(|node| {
                let class = node.held.map(|held| held.class);
                (node.path, class.into_iter().collect())
            })
            .collect())
    }

    fn refused(&self, scene: &str, edit: SceneEdit, expected: &Refusal) -> Outcome {
        let before = files(&self.project)?;
        let done = self.compose(scene, std::slice::from_ref(&edit));
        assert!(
            matches!(&done, Err(ComposeError::Refused(why)) if why == expected),
            "{edit:?} was not refused: {done:?}"
        );
        assert_eq!(files(&self.project)?, before, "{edit:?}");
        Ok(())
    }
}

fn files(project: &Path) -> Made<Vec<Vec<u8>>> {
    let mut held = Vec::new();
    for (file, _) in FILES {
        held.push(fs::read(project.join(file))?);
    }
    Ok(held)
}

fn owned(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    let pairs = pairs.iter();
    pairs
        .map(|(path, class)| ((*path).to_owned(), (*class).to_owned()))
        .collect()
}

#[test]
fn a_composed_scene_is_shown_first_and_then_holds_exactly_the_change() -> Outcome {
    let game = Game::new("compose")?;
    let edits = [
        SceneEdit::Add {
            parent: ".".into(),
            name: "Mark".into(),
            class: "Marker2D".into(),
        },
        SceneEdit::Instance {
            parent: "Mark".into(),
            name: "Again".into(),
            scene: "res://part.tscn".into(),
        },
        SceneEdit::Remove {
            node: "Held".into(),
        },
        SceneEdit::Rename {
            node: "A".into(),
            name: "First".into(),
        },
        SceneEdit::Reparent {
            node: "First".into(),
            parent: "Mark".into(),
        },
        SceneEdit::Reorder {
            node: "Mark".into(),
            index: 0,
        },
        SceneEdit::Transform2D {
            node: "B".into(),
            position: Some([4.0, 5.0]),
            rotation: Some(0.5),
            scale: Some([2.0, 3.0]),
            skew: None,
        },
    ];
    let proposal = game.compose("res://top.tscn", &edits)?;
    // A preview changes nothing.
    assert_eq!(fs::read(game.project.join("top.tscn"))?, TOP.as_bytes());
    let shown: Vec<(&str, &str)> = proposal
        .sets
        .iter()
        .map(|row| (row.node.as_str(), row.property.as_str()))
        .collect();
    assert_eq!(
        shown,
        [
            ("Mark", "added"),
            ("Mark/Again", "instance"),
            ("Held", "removed"),
            ("A", "name"),
            ("First", "parent"),
            ("Mark", "index"),
            ("B", "position"),
            ("B", "rotation"),
            ("B", "scale"),
        ]
    );
    let text = game.publish(&proposal)?;
    assert_eq!(
        game.nodes("res://top.tscn")?,
        owned(&[
            (".", "Node2D"),
            ("Mark", "Marker2D"),
            ("Mark/Again", "Node2D"),
            ("Mark/First", "Node2D"),
            ("Mark/First/Deep", "Node2D"),
            ("B", "Node2D"),
            ("Aimed", "Node2D"),
            ("Follow", "RemoteTransform2D"),
            ("Heard", "Node2D"),
        ])
    );
    for expected in [
        "position = Vector2(4, 5)",
        "rotation = 0.5",
        "scale = Vector2(2, 3)",
        "uid=\"uid://bcompose1part\" path=\"res://part.tscn\"",
        "[connection signal=\"visibility_changed\" from=\"Heard\" to=\"B\"",
        "remote_path = NodePath(\"../Aimed\")",
    ] {
        assert!(text.contains(expected), "{expected}\n{text}");
    }
    // Undo is writing the other side of the same proposal; the engine takes the result again.
    let again = game.compose(
        "res://top.tscn",
        &[SceneEdit::Remove {
            node: "Mark/Again".into(),
        }],
    )?;
    let text = game.publish(&again)?;
    assert!(!text.contains("part.tscn"), "{text}");
    Ok(())
}

#[test]
fn a_node_in_space_and_the_own_nodes_of_an_heir_are_composed() -> Outcome {
    let game = Game::new("compose-space")?;
    let proposal = game.compose(
        "res://space.tscn",
        &[SceneEdit::Transform3D {
            node: "Box".into(),
            position: Some([1.0, 2.0, 3.0]),
            rotation: None,
            scale: Some([2.0, 2.0, 2.0]),
        }],
    )?;
    let text = game.publish(&proposal)?;
    let expected = "transform = Transform3D(2, 0, 0, 0, 2, 0, 0, 0, 2, 1, 2, 3)";
    assert!(text.contains(expected), "{text}");
    let proposal = game.compose(
        "res://heir.tscn",
        &[SceneEdit::Add {
            parent: "Inner".into(),
            name: "Added".into(),
            class: "Node".into(),
        }],
    )?;
    let text = game.publish(&proposal)?;
    // What it inherits is still inherited.
    assert!(text.contains("instance=ExtResource("), "{text}");
    assert!(!text.contains("name=\"Inner\" type="), "{text}");
    assert!(
        text.contains("name=\"Added\" type=\"Node\" parent=\"Inner\""),
        "{text}"
    );
    // A node of its own goes before what it inherits, and is saved there.
    let proposal = game.compose(
        "res://heir.tscn",
        &[SceneEdit::Reorder {
            node: "Own".into(),
            index: 0,
        }],
    )?;
    let text = game.publish(&proposal)?;
    assert!(
        text.contains("name=\"Own\" type=\"Node2D\" parent=\".\" index=\"0\""),
        "{text}"
    );
    Ok(())
}

#[test]
fn what_would_corrupt_a_scene_is_refused_and_changes_nothing() -> Outcome {
    let game = Game::new("compose-refused")?;
    let top = "res://top.tscn";
    let node = |name: &str| name.to_owned();
    let remove = |name: &str| SceneEdit::Remove { node: name.into() };
    let rename = |from: &str, to: &str| SceneEdit::Rename {
        node: from.into(),
        name: to.into(),
    };
    let reparent = |from: &str, to: &str| SceneEdit::Reparent {
        node: from.into(),
        parent: to.into(),
    };
    let add = |parent: &str, name: &str, class: &str| SceneEdit::Add {
        parent: parent.into(),
        name: name.into(),
        class: class.into(),
    };
    game.refused(top, remove("."), &Refusal::Root)?;
    game.refused(
        top,
        remove("Gone"),
        &Refusal::Missing { node: node("Gone") },
    )?;
    let inner = node("Held/Inner");
    game.refused(
        top,
        remove("Held/Inner"),
        &Refusal::Instanced {
            node: inner.clone(),
        },
    )?;
    game.refused(
        top,
        add("Held/Inner", "X", "Node"),
        &Refusal::Instanced { node: inner },
    )?;
    game.refused(
        "res://heir.tscn",
        rename("Inner", "Other"),
        &Refusal::Inherited {
            node: node("Inner"),
        },
    )?;
    game.refused(
        top,
        reparent("A", "A/Deep"),
        &Refusal::Cycle { node: node("A") },
    )?;
    game.refused(
        top,
        rename("A", "B"),
        &Refusal::NameTaken { name: node("B") },
    )?;
    game.refused(
        top,
        rename("A", "a/b"),
        &Refusal::BadName { name: node("a/b") },
    )?;
    game.refused(
        top,
        add(".", "X", "Resource"),
        &Refusal::UnknownClass {
            class: node("Resource"),
        },
    )?;
    game.refused(
        top,
        SceneEdit::Instance {
            parent: ".".into(),
            name: "Me".into(),
            scene: top.into(),
        },
        &Refusal::Recursive { scene: node(top) },
    )?;
    game.refused(
        top,
        SceneEdit::Reorder {
            node: "A".into(),
            index: 40,
        },
        &Refusal::Index { index: 40 },
    )?;
    game.refused(
        "res://space.tscn",
        SceneEdit::Transform2D {
            node: "Box".into(),
            position: Some([1.0, 1.0]),
            rotation: None,
            scale: None,
            skew: None,
        },
        &Refusal::WrongKind { node: node("Box") },
    )?;
    let aimed = Refusal::Referenced {
        by: node("Follow"),
        property: node("remote_path"),
        path: node("../Aimed"),
    };
    game.refused(top, rename("Aimed", "Else"), &aimed)?;
    game.refused(top, remove("Aimed"), &aimed)?;
    let heard = Refusal::Connected {
        node: node("Heard"),
        other: node("B"),
    };
    game.refused(top, remove("B"), &heard)?;
    // Another scene overrides it by name.
    let elsewhere = Refusal::NamedElsewhere {
        file: node("res://user.tscn"),
    };
    let base = "res://base.tscn";
    game.refused(base, rename("Named", "Else"), &elsewhere)?;
    game.refused(base, remove("Named"), &elsewhere)?;
    // What nobody names is free to go.
    assert_eq!(game.compose(base, &[remove("Free")])?.files.len(), 1);
    // A track of an animation is a reference like any other.
    let played = "res://played.tscn";
    let before = files(&game.project)?;
    for edit in [rename("Shown", "Else"), remove("Shown")] {
        let done = game.compose(played, &[edit]);
        assert!(
            matches!(
                &done,
                Err(ComposeError::Refused(Refusal::Referenced { by, path, .. }))
                    if by == "Player" && path == "Shown:position"
            ),
            "a track was broken: {done:?}"
        );
    }
    assert_eq!(files(&game.project)?, before);
    // One with nothing to play may go anywhere.
    let moved = game.compose(played, &[reparent("Idle", "Box")])?;
    assert_eq!(moved.files.len(), 1);
    game.refused(
        "res://odd.tscn",
        add(".", "X", "Node"),
        &Refusal::UnknownClass {
            class: node("NoSuchClass"),
        },
    )?;
    let absent = node("res://absent.tscn");
    game.refused(
        top,
        SceneEdit::Instance {
            parent: ".".into(),
            name: "X".into(),
            scene: absent.clone(),
        },
        &Refusal::NotAScene { scene: absent },
    )?;
    Ok(())
}

#[test]
fn a_class_of_the_installed_game_library_can_be_added() -> Outcome {
    let project = crate::installed("compose-game")?;
    let scene = "[gd_scene format=3]\n\n[node name=\"Top\" type=\"Node\"]\n";
    fs::write(project.join("top.tscn"), scene)?;
    let game = Game {
        project,
        state: repository().join("target/game-project-compose-game-state"),
        engine: launch::godot()?,
    };
    let proposal = game.compose(
        "res://top.tscn",
        &[SceneEdit::Add {
            parent: ".".into(),
            name: "Hero".into(),
            class: "Actor".into(),
        }],
    )?;
    let text = game.publish(&proposal)?;
    assert!(
        text.contains("name=\"Hero\" type=\"Actor\" parent=\".\""),
        "{text}"
    );
    Ok(())
}
