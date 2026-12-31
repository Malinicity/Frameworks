//! An instance of an imported model is carried inside the scene with its meshes, materials and
//! textures: the sources can then leave the project.

use super::super::Game;
use super::prepared;
use crate::support::{Made, Outcome};
use builder::{Clip, ComposeError, PropertyValue, Refusal, SceneEdit, Track};
use std::fs;
use std::sync::atomic::AtomicBool;

#[path = "compose_detach.rs"]
mod detach;

#[path = "compose_local_inherited.rs"]
mod inherited;

/// One triangle with a material whose texture is a picture embedded in the file, as a `.glb`
/// holds it.
pub(super) const MODEL: &str = r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
"nodes":[{"name":"Body","mesh":0}],
"meshes":[{"name":"Tri","primitives":[{"attributes":{"POSITION":0,"TEXCOORD_0":1},"material":0}]}],
"materials":[{"name":"Skin","pbrMetallicRoughness":{"baseColorTexture":{"index":0}}}],
"textures":[{"source":0}],
"images":[{"name":"Paint","mimeType":"image/png","uri":"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg=="}],
"accessors":[{"bufferView":0,"componentType":5126,"count":3,"type":"VEC3","min":[0,0,0],"max":[1,1,0]},
{"bufferView":1,"componentType":5126,"count":3,"type":"VEC2"}],
"bufferViews":[{"buffer":0,"byteLength":36},{"buffer":0,"byteOffset":36,"byteLength":24}],
"buffers":[{"byteLength":60,"uri":"data:application/octet-stream;base64,AAAAAAAAAAAAAAAAAACAPwAAAAAAAAAAAAAAAAAAgD8AAAAAAAAAAAAAAAAAAIA/AAAAAAAAAAAAAIA/"}]}"#;

#[test]
fn a_model_made_local_leaves_the_scene_without_its_files() -> Outcome {
    let game = prepared("compose-local")?;
    fs::write(game.project.join("model.gltf"), MODEL)?;
    fs::write(
        game.project.join("stage.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Stage\" type=\"Node3D\"]\n",
    )?;
    builder::import(&game.engine, &game.project, &AtomicBool::new(false))?;
    let edits = [
        SceneEdit::Instance {
            parent: ".".into(),
            name: "Hero".into(),
            scene: "res://model.gltf".into(),
        },
        SceneEdit::MakeLocal {
            node: "Hero".into(),
        },
    ];
    let proposal = game.compose("res://stage.tscn", &edits)?;
    let text = game.publish(&proposal)?;
    assert!(!text.contains("ext_resource"), "{text}");
    for class in [
        "ArrayMesh",
        "StandardMaterial3D",
        "PortableCompressedTexture2D",
    ] {
        let held = ["[sub_resource type=\"", class, "\""].concat();
        assert!(text.contains(&held), "{class}\n{text}");
    }
    // Every source and record of the model is gone: the scene still loads whole.
    remove_model(&game)?;
    let again = game.compose(
        "res://stage.tscn",
        &[SceneEdit::Rename {
            node: "Hero".into(),
            name: "Body2".into(),
        }],
    )?;
    let text = game.publish(&again)?;
    assert!(!pictures(&text).is_empty(), "{text}");
    Ok(())
}

/// The pixels every carried texture of a scene says it holds.
fn pictures(text: &str) -> Vec<&str> {
    let held = text.lines().filter(|line| line.starts_with("_data = "));
    held.collect()
}

/// A stage beside `model.gltf`, whose texture is embedded as `handling` says.
fn embedded(name: &str, handling: &str) -> Made<Game> {
    let game = prepared(name)?;
    fs::write(game.project.join("model.gltf"), MODEL)?;
    fs::write(
        game.project.join("stage.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Stage\" type=\"Node3D\"]\n",
    )?;
    let cancel = AtomicBool::new(false);
    builder::import(&game.engine, &game.project, &cancel)?;
    let asked = "res://model.gltf";
    let held = builder::import_record(&game.project, asked)?.ok_or("not imported")?;
    let option = "gltf/embedded_image_handling".to_owned();
    let changes = [(option, builder::Json::Number(handling.into()))];
    let after = builder::with_import_options(&held, &changes)?;
    // The pictures of the first import are the user's to delete.
    for picture in &held.extracted {
        fs::remove_file(game.project.join(picture.trim_start_matches("res://")))?;
    }
    builder::reimport(
        &game.engine,
        &game.project,
        asked,
        (&held.bytes, &after),
        &cancel,
    )?;
    Ok(game)
}

fn carried() -> [SceneEdit; 2] {
    [
        SceneEdit::Instance {
            parent: ".".into(),
            name: "Hero".into(),
            scene: "res://model.gltf".into(),
        },
        SceneEdit::MakeLocal {
            node: "Hero".into(),
        },
    ]
}

fn renamed() -> [SceneEdit; 1] {
    [SceneEdit::Rename {
        node: "Hero".into(),
        name: "Body2".into(),
    }]
}

/// Extracted (1), Basis Universal (2) and uncompressed (3): the texture keeps its pixels,
/// compressed, when carried inside and after every later save.
#[test]
fn a_model_keeps_its_textures_through_later_saves() -> Outcome {
    let ways = [
        ("compose-extracted", "1"),
        ("compose-basis", "2"),
        ("compose-raw", "3"),
    ];
    for (name, handling) in ways {
        let game = embedded(name, handling)?;
        let proposal = game.compose("res://stage.tscn", &carried())?;
        let text = game.publish(&proposal)?;
        assert!(!text.contains("ext_resource"), "{handling}\n{text}");
        let held = "[sub_resource type=\"PortableCompressedTexture2D\"";
        assert!(text.contains(held), "{handling}\n{text}");
        let raw = "[sub_resource type=\"Image\"";
        assert!(!text.contains(raw), "{handling}\n{text}");
        assert_eq!(pictures(&text).len(), 1, "{handling}\n{text}");
        let again = game.compose("res://stage.tscn", &renamed())?;
        let after = game.publish(&again)?;
        assert_eq!(pictures(&after), pictures(&text), "{handling}\n{after}");
    }
    Ok(())
}

const PART: &str = r#"[gd_scene format=3]

[ext_resource type="Material" path="res://skin.tres" id="1"]

[sub_resource type="BoxMesh" id="box"]

[node name="Part" type="Node3D"]

[node name="Body" type="MeshInstance3D" parent="."]
mesh = SubResource("box")
material_override = ExtResource("1")
"#;

/// A resource of the project that nothing imported is one truth: it stays where it is.
#[test]
fn a_shared_resource_of_the_project_stays_a_reference() -> Outcome {
    let game = prepared("compose-shared")?;
    fs::write(
        game.project.join("skin.tres"),
        "[gd_resource type=\"StandardMaterial3D\" format=3]\n\n[resource]\nroughness = 0.5\n",
    )?;
    fs::write(game.project.join("part.tscn"), PART)?;
    fs::write(
        game.project.join("stage.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Stage\" type=\"Node3D\"]\n",
    )?;
    builder::import(&game.engine, &game.project, &AtomicBool::new(false))?;
    let edits = [
        SceneEdit::Instance {
            parent: ".".into(),
            name: "Piece".into(),
            scene: "res://part.tscn".into(),
        },
        SceneEdit::MakeLocal {
            node: "Piece".into(),
        },
    ];
    let proposal = game.compose("res://stage.tscn", &edits)?;
    let text = game.publish(&proposal)?;
    assert!(text.contains("path=\"res://skin.tres\""), "{text}");
    let copy = "[sub_resource type=\"StandardMaterial3D\"";
    assert!(!text.contains(copy), "{text}");
    assert!(text.contains("[sub_resource type=\"BoxMesh\""), "{text}");
    assert!(!text.contains("res://part.tscn"), "{text}");
    Ok(())
}

const RIGS: &str = r#"[gd_scene format=3]

[node name="Stage" type="Node3D"]

[node name="Model" type="Node3D" parent="."]

[node name="Skeleton" type="Skeleton3D" parent="."]
bones/0/name = "Hips"
bones/0/parent = -1
bones/0/rest = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0)

[node name="AnimationPlayer" type="AnimationPlayer" parent="."]

[node name="Clips" type="AnimationPlayer" parent="."]

[node name="Bare" type="Node3D" parent="."]

[node name="Clips" type="AnimationPlayer" parent="Bare"]

[node name="Boneless" type="Node3D" parent="."]

[node name="Model" type="Node3D" parent="Boneless"]

[node name="Skeleton" type="Skeleton3D" parent="Boneless"]

[node name="Clips" type="AnimationPlayer" parent="Boneless"]
"#;

/// A clip given to a player whose root does not have what a track moves would play nothing.
#[test]
fn clips_whose_tracks_reach_nothing_are_refused() -> Outcome {
    let game = prepared("compose-tracks")?;
    fs::write(game.project.join("stage.tscn"), RIGS)?;
    let turned = |name: &str, node: &str, bone: Option<&str>| {
        SceneEdit::Key(Clip {
            player: "AnimationPlayer".into(),
            name: name.into(),
            length: Some(1.0),
            looping: None,
            tracks: vec![Track {
                node: node.into(),
                bone: bone.map(Into::into),
                property: "rotation".into(),
                keys: vec![(0.0, PropertyValue::Numbers(vec![0.0, 0.0, 0.0]))],
            }],
            calls: Vec::new(),
            keep: false,
        })
    };
    let to = |node: &str| {
        [
            turned("death", "Model", None),
            turned("fall", "Skeleton", Some("Hips")),
            SceneEdit::CopyAnimations {
                from: "AnimationPlayer".into(),
                node: node.into(),
            },
        ]
    };
    for (player, clip, path) in [
        ("Bare/Clips", "death", "Model:rotation"),
        ("Boneless/Clips", "fall", "Skeleton:Hips"),
    ] {
        let expected = Refusal::Referenced {
            by: player.into(),
            property: ["clip ", clip].concat(),
            path: path.into(),
        };
        let done = game.compose("res://stage.tscn", &to(player));
        assert!(
            matches!(&done, Err(ComposeError::Refused(why)) if *why == expected),
            "{player}: {done:?}"
        );
    }
    let proposal = game.compose("res://stage.tscn", &to("Clips"))?;
    game.publish(&proposal)?;
    Ok(())
}

fn remove_model(game: &Game) -> Made<()> {
    for held in fs::read_dir(&game.project)? {
        let held = held?;
        if held.file_name().to_string_lossy().starts_with("model") {
            fs::remove_file(held.path())?;
        }
    }
    fs::remove_dir_all(game.project.join(".godot").join("imported"))?;
    Ok(())
}

/// A node with one clip, `CLIP`, of its movement.
const MOVING: &str = r#"{"asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
"nodes":[{"name":"Body"}],
"animations":[{"name":"CLIP","channels":[{"sampler":0,"target":{"node":0,"path":"translation"}}],"samplers":[{"input":0,"output":1}]}],
"accessors":[{"bufferView":0,"componentType":5126,"count":2,"type":"SCALAR","min":[0],"max":[1]},
{"bufferView":1,"componentType":5126,"count":2,"type":"VEC3"}],
"bufferViews":[{"buffer":0,"byteLength":8},{"buffer":0,"byteOffset":8,"byteLength":24}],
"buffers":[{"byteLength":32,"uri":"data:application/octet-stream;base64,AAAAAAAAgD8AAAAAAAAAAAAAAAAAAAAAAACAPwAAAAA="}]}"#;

#[test]
fn the_clips_of_several_models_are_gathered_into_one_player() -> Outcome {
    let game = prepared("compose-clips")?;
    for (file, clip) in [("idle.gltf", "Idle_0"), ("walk.gltf", "Walk_0")] {
        fs::write(game.project.join(file), MOVING.replace("CLIP", clip))?;
    }
    fs::write(
        game.project.join("stage.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Stage\" type=\"Node3D\"]\n",
    )?;
    builder::import(&game.engine, &game.project, &AtomicBool::new(false))?;
    let part = |name: &str, scene: &str| SceneEdit::Instance {
        parent: ".".into(),
        name: name.into(),
        scene: scene.into(),
    };
    let gather = |from: &str| SceneEdit::CopyAnimations {
        from: [from, "/AnimationPlayer"].concat(),
        node: "Clips".into(),
    };
    let remove = |node: &str| SceneEdit::Remove { node: node.into() };
    let edits = [
        part("Idle", "res://idle.gltf"),
        part("Walk", "res://walk.gltf"),
        SceneEdit::Add {
            parent: ".".into(),
            name: "Clips".into(),
            class: "AnimationPlayer".into(),
        },
        // What the tracks move, under the root of the player.
        SceneEdit::Add {
            parent: ".".into(),
            name: "Body".into(),
            class: "Node3D".into(),
        },
        gather("Idle"),
        gather("Walk"),
        remove("Idle"),
        remove("Walk"),
    ];
    let proposal = game.compose("res://stage.tscn", &edits)?;
    let text = game.publish(&proposal)?;
    assert!(!text.contains("ext_resource"), "{text}");
    for clip in ["&\"Idle_0\"", "&\"Walk_0\""] {
        assert!(text.contains(clip), "{clip}\n{text}");
    }
    assert_eq!(
        text.matches("type=\"AnimationLibrary\"").count(),
        1,
        "{text}"
    );
    Ok(())
}

/// Files of one rig name their clip the same: each is renamed once it is in the player.
#[test]
fn clips_of_one_name_are_gathered_by_renaming_them() -> Outcome {
    let game = prepared("compose-rename")?;
    for file in ["idle.gltf", "walk.gltf"] {
        fs::write(game.project.join(file), MOVING.replace("CLIP", "mixamo"))?;
    }
    fs::write(
        game.project.join("stage.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Stage\" type=\"Node3D\"]\n\n[node name=\"Body\" type=\"Node3D\" parent=\".\"]\n\n[node name=\"Clips\" type=\"AnimationPlayer\" parent=\".\"]\n",
    )?;
    builder::import(&game.engine, &game.project, &AtomicBool::new(false))?;
    let part = |name: &str, scene: &str| SceneEdit::Instance {
        parent: ".".into(),
        name: name.into(),
        scene: scene.into(),
    };
    let gather = |from: &str| SceneEdit::CopyAnimations {
        from: [from, "/AnimationPlayer"].concat(),
        node: "Clips".into(),
    };
    let renamed = |from: &str, to: &str| SceneEdit::RenameAnimation {
        node: "Clips".into(),
        animation: from.into(),
        name: to.into(),
    };
    let remove = |node: &str| SceneEdit::Remove { node: node.into() };
    let first = [
        part("Idle", "res://idle.gltf"),
        gather("Idle"),
        remove("Idle"),
        SceneEdit::Set {
            node: "Clips".into(),
            property: "autoplay".into(),
            value: PropertyValue::Text("mixamo".into()),
        },
        renamed("mixamo", "idle"),
        part("Walk", "res://walk.gltf"),
        gather("Walk"),
        remove("Walk"),
        renamed("mixamo", "walk"),
    ];
    let proposal = game.compose("res://stage.tscn", &first)?;
    let text = game.publish(&proposal)?;
    for held in ["&\"idle\"", "&\"walk\"", "autoplay = &\"idle\""] {
        assert!(text.contains(held), "{held}\n{text}");
    }
    // The library no longer names it; the clip keeps its resource name, as in the engine.
    assert!(!text.contains("&\"mixamo\""), "{text}");
    // A clip there is not, a name there is already and the rest pose are refused.
    for (from, to) in [("gone", "run"), ("idle", "walk"), ("idle", "RESET")] {
        let done = game.compose("res://stage.tscn", &[renamed(from, to)]);
        assert!(
            matches!(&done, Err(why) if why.to_string().contains("clip")),
            "{from} {to}: {done:?}"
        );
    }
    Ok(())
}

#[test]
fn the_library_of_a_model_is_copied_into_the_scene() -> Outcome {
    let game = prepared("compose-model-library")?;
    fs::write(
        game.project.join("idle.gltf"),
        MOVING.replace("CLIP", "Idle_0"),
    )?;
    fs::write(
        game.project.join("stage.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Stage\" type=\"Node3D\"]\n",
    )?;
    builder::import(&game.engine, &game.project, &AtomicBool::new(false))?;
    let edits = [
        SceneEdit::Instance {
            parent: ".".into(),
            name: "Idle".into(),
            scene: "res://idle.gltf".into(),
        },
        SceneEdit::Add {
            parent: ".".into(),
            name: "Clips".into(),
            class: "AnimationPlayer".into(),
        },
        SceneEdit::CopyProperty {
            from: "Idle/AnimationPlayer".into(),
            node: "Clips".into(),
            property: "libraries/".into(),
        },
        SceneEdit::Remove {
            node: "Idle".into(),
        },
    ];
    let proposal = game.compose("res://stage.tscn", &edits)?;
    let text = game.publish(&proposal)?;
    assert!(!text.contains("ext_resource"), "{text}");
    assert!(text.contains("&\"Idle_0\""), "{text}");
    Ok(())
}
