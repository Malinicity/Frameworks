//! What a game could not do with a scene: each case is composed, published and read back.

use super::Game;
use crate::support::{Made, Outcome};
use builder::{Composition, Inspection, PropertyValue, RagdollBone, SceneEdit, inspect};
use std::fs;
use std::sync::atomic::AtomicBool;

fn set(node: &str, property: &str, value: PropertyValue) -> SceneEdit {
    SceneEdit::Set {
        node: node.into(),
        property: property.into(),
        value,
    }
}

fn read(game: &Game, scene: &str, node: &str) -> Made<Inspection> {
    let request = Composition {
        root: &game.state,
        engine: Some(&game.engine),
        project: &game.project,
        scene,
        edits: &[],
    };
    Ok(inspect(&request, node, &AtomicBool::new(false))?)
}

/// What the value of a property and its mark say.
fn held<'a>(read: &'a Inspection, name: &str) -> Made<(&'a str, bool)> {
    let found = read.properties.iter().find(|held| held.name == name);
    let found = found.ok_or_else(|| ["no property ", name].concat())?;
    Ok((&found.value, found.overridden))
}

/// A project of the case. `FRAMEWORKS_TEST_PROJECTS` names another folder to make it in.
fn prepared(name: &str, files: &[(&str, &str)]) -> Made<Game> {
    let game = match std::env::var_os("FRAMEWORKS_TEST_PROJECTS") {
        None => Game::new(name)?,
        Some(folder) => {
            let folder = std::path::PathBuf::from(folder);
            let project = folder.join(name);
            crate::launch::clear(&project)?;
            fs::create_dir_all(&project)?;
            let held = "config_version=5\n\n[application]\n\nconfig/name=\"compose\"\n";
            fs::write(project.join("project.godot"), held)?;
            Game {
                project,
                state: folder.join([name, "-s"].concat()),
                engine: crate::launch::godot()?,
            }
        }
    };
    for (file, text) in files {
        fs::write(game.project.join(file), text)?;
    }
    Ok(game)
}

/// A 2 by 2 picture in the simplest format there is: 32 bit uncompressed TGA.
fn picture() -> Vec<u8> {
    let mut held = vec![0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 32, 8];
    held.extend([10, 20, 30, 255].repeat(4));
    held
}

#[cfg(windows)]
#[test]
fn a_picture_and_a_font_from_outside_the_project_are_held_by_the_scene() -> Outcome {
    let game = prepared("compose-outside", &[("screen.tscn", SCREEN)])?;
    let art = game.project.with_extension("tga");
    fs::write(&art, picture())?;
    let art = art.to_str().ok_or("the picture has no name in text")?;
    let given = |held: &str| PropertyValue::Resource(held.into());
    let edits = [
        add("A", "TextureRect"),
        add("B", "TextureRect"),
        add("L", "Label"),
        set("A", "texture", given(art)),
        set("B", "texture", given(art)),
        set(
            "L",
            "theme_override_fonts/font",
            given("C:/Windows/Fonts/arial.ttf"),
        ),
    ];
    let saved = made(&game, "res://screen.tscn", &edits)?;
    let count = |class: &str| saved.matches(&["type=\"", class, "\""].concat()).count();
    // One file named twice is one resource of the scene.
    assert_eq!(count("PortableCompressedTexture2D"), 1);
    assert_eq!(count("FontFile"), 1);
    assert!(!saved.contains("ext_resource"));
    // A file of the disk that is no picture and no font is refused before the engine starts.
    let other = [set(".", "theme", given("C:/Windows/win.ini"))];
    let refused = game.compose("res://screen.tscn", &other);
    assert!(
        matches!(
            refused,
            Err(builder::ComposeError::Refused(
                builder::Refusal::NotEmbeddable { .. }
            ))
        ),
        "{refused:?}"
    );
    // What the scene holds now is given on like any other resource of its own.
    let again = [
        add("M", "Label"),
        set(
            "M",
            "theme_override_fonts/font",
            given("L:theme_override_fonts/font"),
        ),
    ];
    made(&game, "res://screen.tscn", &again)?;
    Ok(())
}

const LEAF: &str = "[gd_scene format=3]\n\n[sub_resource type=\"CanvasItemMaterial\" id=\"m\"]\n\n[node name=\"Leaf\" type=\"Node2D\"]\n\n[node name=\"Dot\" type=\"Node2D\" parent=\".\"]\nmaterial = SubResource(\"m\")\n";
const MID: &str = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://leaf.tscn\" id=\"1\"]\n\n[node name=\"Mid\" type=\"Node2D\"]\n\n[node name=\"Inner\" parent=\".\" instance=ExtResource(\"1\")]\n";
const OUTER: &str = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://mid.tscn\" id=\"1\"]\n\n[node name=\"Outer\" type=\"Node2D\"]\n\n[node name=\"Held\" parent=\".\" instance=ExtResource(\"1\")]\n";

/// Compose, publish and give back the text the scene then has.
fn made(game: &Game, scene: &str, edits: &[SceneEdit]) -> Made<String> {
    let proposal = game.compose(scene, edits)?;
    game.publish(&proposal)
}

fn add(name: &str, class: &str) -> SceneEdit {
    SceneEdit::Add {
        parent: ".".into(),
        name: name.into(),
        class: class.into(),
    }
}

fn text(held: &str) -> PropertyValue {
    PropertyValue::Text(held.into())
}

const SCREEN: &str = "[gd_scene format=3]\n\n[node name=\"Screen\" type=\"Control\"]\n";

#[test]
fn a_control_takes_a_theme_type_variation() -> Outcome {
    let game = prepared("compose-variation", &[("screen.tscn", SCREEN)])?;
    let edits = [
        add("P", "Panel"),
        set("P", "theme_type_variation", text("Shade")),
    ];
    let saved = made(&game, "res://screen.tscn", &edits)?;
    assert!(
        saved.contains("theme_type_variation = &\"Shade\""),
        "{saved}"
    );
    Ok(())
}

#[test]
fn a_theme_declares_a_type_variation() -> Outcome {
    let game = prepared("compose-base-type", &[("screen.tscn", SCREEN)])?;
    let edits = [
        set(".", "theme", PropertyValue::New("Theme".into())),
        set(".", "theme:Shade/base_type", text("Panel")),
        set(".", "theme:Shade/constants/margin", PropertyValue::Int(4)),
    ];
    let saved = made(&game, "res://screen.tscn", &edits)?;
    assert!(saved.contains("Shade/base_type = &\"Panel\""), "{saved}");
    Ok(())
}

#[test]
fn a_reset_item_of_a_theme_leaves_the_theme() -> Outcome {
    let game = prepared("compose-theme-reset", &[("screen.tscn", SCREEN)])?;
    let edits = [
        set(".", "theme", PropertyValue::New("Theme".into())),
        set(".", "theme:Shade/base_type", text("Panel")),
        set(".", "theme:Shade/constants/margin", PropertyValue::Int(4)),
        set(".", "theme:Button/styles/normal", PropertyValue::Nothing),
        set(
            ".",
            "theme:Button/constants/h_separation",
            PropertyValue::Int(2),
        ),
    ];
    let saved = made(&game, "res://screen.tscn", &edits)?;
    assert!(saved.contains("Button/styles/normal = null"), "{saved}");
    // An item given nothing, a given one, a variation and one the theme never held.
    let reset = [
        "theme:Button/styles/normal",
        "theme:Shade/constants/margin",
        "theme:Shade/base_type",
        "theme:Button/colors/font_color",
    ]
    .map(|property| SceneEdit::Reset {
        node: ".".into(),
        property: property.into(),
    });
    let saved = made(&game, "res://screen.tscn", &reset)?;
    assert!(!saved.contains("Shade/"), "{saved}");
    assert!(!saved.contains("Button/styles"), "{saved}");
    assert!(!saved.contains("Button/colors"), "{saved}");
    assert!(
        saved.contains("Button/constants/h_separation = 2"),
        "{saved}"
    );
    Ok(())
}

#[test]
fn the_root_of_a_scene_is_renamed_and_its_instances_stay() -> Outcome {
    let game = prepared("compose-root", &[("leaf.tscn", LEAF), ("mid.tscn", MID)])?;
    let renamed = SceneEdit::Rename {
        node: ".".into(),
        name: "Frond".into(),
    };
    let saved = made(&game, "res://leaf.tscn", &[renamed])?;
    assert!(
        saved.contains("[node name=\"Frond\" type=\"Node2D\""),
        "{saved}"
    );
    assert!(saved.contains("[node name=\"Dot\""), "{saved}");
    let seen = read(&game, "res://mid.tscn", "Inner")?;
    assert_eq!(seen.from.as_deref(), Some("res://leaf.tscn"));
    Ok(())
}

const SPACE: &str = "[gd_scene format=3]\n\n[node name=\"Space\" type=\"Node3D\"]\n";

#[test]
fn a_textured_mesh_is_moved_from_one_scene_to_another() -> Outcome {
    let files = [("env.tscn", SPACE), ("point.tscn", SPACE)];
    let game = prepared("compose-moved", &files)?;
    let art = game.project.with_extension("tga");
    fs::write(&art, picture())?;
    let art = art.to_str().ok_or("the picture has no name in text")?;
    let new = |class: &str| PropertyValue::New(class.into());
    let edits = [
        add("Beacon", "MeshInstance3D"),
        set("Beacon", "mesh", new("BoxMesh")),
        set("Beacon", "mesh:material", new("StandardMaterial3D")),
        set(
            "Beacon",
            "mesh:material:albedo_texture",
            PropertyValue::Resource(art.into()),
        ),
    ];
    made(&game, "res://env.tscn", &edits)?;
    let copied = SceneEdit::CopyProperty {
        from: "Env/Beacon".into(),
        node: "Glow".into(),
        property: "mesh".into(),
    };
    let edits = [
        SceneEdit::Instance {
            parent: ".".into(),
            name: "Env".into(),
            scene: "res://env.tscn".into(),
        },
        add("Glow", "MeshInstance3D"),
        copied,
        SceneEdit::Remove { node: "Env".into() },
    ];
    let saved = made(&game, "res://point.tscn", &edits)?;
    assert!(!saved.contains("env.tscn"), "{saved:.3000}");
    assert!(
        saved.contains("PortableCompressedTexture2D"),
        "{saved:.3000}"
    );
    assert!(saved.contains("_data = "), "{saved:.3000}");
    // What the engine reads of it again still has its pixels and can be made its own.
    let unique = [SceneEdit::MakeUnique {
        node: "Glow".into(),
        property: "mesh".into(),
    }];
    let again = game.compose("res://point.tscn", &unique)?;
    assert!(again.unchanged(&game.project).is_ok());
    Ok(())
}

#[test]
fn collision_is_made_from_a_mesh_and_saved_with_the_scene() -> Outcome {
    let game = prepared("compose-collision", &[("env.tscn", SPACE)])?;
    let scene = "res://env.tscn";
    let shaped = |shape| SceneEdit::CreateCollision {
        node: "Wall".into(),
        shape,
    };
    let mut edits = vec![
        add("Wall", "MeshInstance3D"),
        set("Wall", "mesh", PropertyValue::New("BoxMesh".into())),
    ];
    edits.extend(builder::Collision::ALL.into_iter().map(shaped));
    let saved = made(&game, scene, &edits)?;
    let count = |held: &str| saved.matches(held).count();
    assert_eq!(count("type=\"StaticBody3D\""), 3, "{saved:.4000}");
    assert_eq!(count("type=\"ConcavePolygonShape3D\""), 1, "{saved:.4000}");
    assert!(count("type=\"ConvexPolygonShape3D\"") >= 2, "{saved:.4000}");
    let bare = [
        add("Bare", "MeshInstance3D"),
        SceneEdit::CreateCollision {
            node: "Bare".into(),
            shape: builder::Collision::Trimesh,
        },
    ];
    assert!(game.compose(scene, &bare).is_err());
    Ok(())
}

/// What the engine says of a shader that does not compile reaches the caller, with the line,
/// the node and the property.
#[test]
fn a_shader_that_does_not_compile_is_told_with_its_line_node_and_property() -> Outcome {
    let game = prepared("compose-shader", &[("env.tscn", SPACE)])?;
    let code = "shader_type spatial;\nvoid fragment() {\n\tALBEDO = vec3(INSTANCE_CUSTOM.x);\n}\n";
    let new = |class: &str| PropertyValue::New(class.into());
    let edits = [
        add("Wall", "MeshInstance3D"),
        set("Wall", "material_override", new("ShaderMaterial")),
        set("Wall", "material_override:shader", new("Shader")),
        set(
            "Wall",
            "material_override:shader:code",
            PropertyValue::Text(code.into()),
        ),
    ];
    let Err(refused) = game.compose("res://env.tscn", &edits) else {
        return Err("a shader that does not compile was accepted".into());
    };
    let said = refused.to_string();
    assert!(
        said.contains("SHADER ERROR:") && said.contains("line 3"),
        "{said}"
    );
    assert!(
        said.contains("Wall material_override:shader:code"),
        "{said}"
    );
    Ok(())
}

/// A skeleton of three bones standing one above the other.
const RIG: &str = "[gd_scene format=3]\n\n[node name=\"Rig\" type=\"Node3D\"]\n\n[node name=\"Skeleton3D\" type=\"Skeleton3D\" parent=\".\"]\nbones/0/name = \"Hips\"\nbones/0/parent = -1\nbones/0/rest = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 0)\nbones/1/name = \"Spine\"\nbones/1/parent = 0\nbones/1/rest = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0.5, 0)\nbones/2/name = \"Head\"\nbones/2/parent = 1\nbones/2/rest = Transform3D(1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0.3, 0)\n";

#[test]
fn a_ragdoll_is_made_from_a_table_of_main_bones() -> Outcome {
    let game = prepared("compose-ragdoll", &[("rig.tscn", RIG)])?;
    let scene = "res://rig.tscn";
    let row = |bone: &str, toward: &str| RagdollBone {
        bone: bone.into(),
        toward: toward.into(),
        radius: 0.1,
        mass: 5.0,
        swing: 30.0,
        twist: 20.0,
    };
    let fall = |bones| SceneEdit::CreateRagdoll {
        node: "Skeleton3D".into(),
        bones,
    };
    let Err(refused) = game.compose(scene, &[fall(vec![row("Tail", "")])]) else {
        return Err("a bone the skeleton has not was accepted".into());
    };
    assert!(refused.to_string().contains("Tail"), "{refused:?}");
    let rows = vec![row("Hips", "Spine"), row("Spine", "")];
    let saved = made(&game, scene, &[fall(rows)])?;
    let count = |held: &str| saved.matches(held).count();
    assert_eq!(count("type=\"PhysicalBoneSimulator3D\""), 1, "{saved}");
    assert_eq!(count("type=\"PhysicalBone3D\""), 2, "{saved}");
    assert_eq!(count("type=\"CapsuleShape3D\""), 2, "{saved}");
    for held in [
        "bone_name = \"Spine\"",
        "joint_type = 2",
        "joint_constraints/swing_span = 30",
        // Twenty degrees as the engine reads them back: it keeps radians.
        "joint_constraints/twist_span = 19.99999",
        "mass = 5.0",
        "height = 0.5",
    ] {
        assert!(saved.contains(held), "{held}\n{saved}");
    }
    Ok(())
}

const CLIPPED: &str = "[gd_scene format=3]\n\n[sub_resource type=\"Animation\" id=\"a\"]\n\n[sub_resource type=\"Animation\" id=\"b\"]\n\n[sub_resource type=\"AnimationLibrary\" id=\"l\"]\n_data = {\n&\"idle\": SubResource(\"a\"),\n&\"tailspin\": SubResource(\"b\")\n}\n\n[node name=\"Clipped\" type=\"Node\"]\n\n[node name=\"Player\" type=\"AnimationPlayer\" parent=\".\"]\nlibraries/ = SubResource(\"l\")\nautoplay = \"idle\"\n";

#[test]
fn a_clip_is_removed_unless_the_scene_names_it() -> Outcome {
    let game = prepared("compose-unclip", &[("clipped.tscn", CLIPPED)])?;
    let scene = "res://clipped.tscn";
    let removed = |name: &str| SceneEdit::RemoveAnimation {
        node: "Player".into(),
        animation: name.into(),
    };
    let refused = game.compose(scene, &[removed("idle")]);
    assert!(
        matches!(
            refused,
            Err(builder::ComposeError::Refused(
                builder::Refusal::Referenced { .. }
            ))
        ),
        "{refused:?}"
    );
    let saved = made(&game, scene, &[removed("tailspin")])?;
    assert!(saved.contains("&\"idle\""), "{saved}");
    assert!(!saved.contains("tailspin"), "{saved}");
    Ok(())
}

const ARMED: &str = "[gd_scene format=3]\n\n[node name=\"Armed\" type=\"Node3D\"]\n\n[node name=\"Rig\" type=\"Skeleton3D\" parent=\".\"]\nbones/0/name = \"Hand-R\"\nbones/0/parent = -1\n";

#[test]
fn an_attachment_names_a_bone_of_an_external_skeleton() -> Outcome {
    let game = prepared("compose-bone", &[("armed.tscn", ARMED)])?;
    let scene = "res://armed.tscn";
    let edits = [
        add("Weapon", "BoneAttachment3D"),
        set("Weapon", "use_external_skeleton", PropertyValue::Bool(true)),
        set(
            "Weapon",
            "external_skeleton",
            PropertyValue::Node("Rig".into()),
        ),
        set("Weapon", "bone_name", text("Hand-R")),
    ];
    let saved = made(&game, scene, &edits)?;
    assert!(saved.contains("bone_name = \"Hand-R\""), "{saved}");
    assert!(saved.contains("bone_idx = 0"), "{saved}");
    Ok(())
}

const PILLARS: &str = "[gd_scene format=3]\n\n[sub_resource type=\"StandardMaterial3D\" id=\"mat\"]\nroughness = 0.25\n\n[sub_resource type=\"ArrayMesh\" id=\"mesh\"]\n_surfaces = [{\n\"aabb\": AABB(0, 0, 0, 1, 1, 1),\n\"format\": 34359738369,\n\"material\": SubResource(\"mat\"),\n\"primitive\": 3,\n\"vertex_count\": 3,\n\"vertex_data\": PackedByteArray(0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)\n}]\n\n[node name=\"Pillars\" type=\"Node3D\"]\n\n[node name=\"Beacon\" type=\"MeshInstance3D\" parent=\".\"]\nmesh = SubResource(\"mesh\")\n\n[node name=\"Pillar\" type=\"MeshInstance3D\" parent=\".\"]\nmesh = SubResource(\"mesh\")\n";

#[test]
fn a_surface_material_of_a_held_mesh_is_given_to_another() -> Outcome {
    let game = prepared("compose-surface", &[("pillars.tscn", PILLARS)])?;
    let scene = "res://pillars.tscn";
    let held = "Beacon:mesh:surface_0/material";
    let edits = [set(
        "Pillar",
        "surface_material_override/0",
        PropertyValue::Resource(held.into()),
    )];
    let saved = made(&game, scene, &edits)?;
    assert!(
        saved.contains("surface_material_override/0 = SubResource("),
        "{saved}"
    );
    let seen = read(&game, scene, "Beacon")?;
    assert!(held_named(&seen, "mesh:surface_0/material"), "not listed");
    Ok(())
}

fn held_named(read: &Inspection, name: &str) -> bool {
    read.properties.iter().any(|held| held.name == name)
}

const WALKED: &str = "[gd_scene format=3]\n\n[node name=\"Walked\" type=\"NavigationRegion3D\"]\n";

#[test]
fn a_box_is_given_to_a_property_that_takes_one() -> Outcome {
    let game = prepared("compose-box", &[("walked.tscn", WALKED)])?;
    let scene = "res://walked.tscn";
    let numbers = |held: &[f64]| PropertyValue::Numbers(held.to_vec());
    let edits = [
        set(
            ".",
            "navigation_mesh",
            PropertyValue::New("NavigationMesh".into()),
        ),
        set(
            ".",
            "navigation_mesh:filter_baking_aabb",
            numbers(&[0.0, 1.0, 2.0, 10.0, 5.0, 8.0]),
        ),
    ];
    let saved = made(&game, scene, &edits)?;
    assert!(
        saved.contains("filter_baking_aabb = AABB(0, 1, 2, 10, 5, 8)"),
        "{saved}"
    );
    Ok(())
}

#[test]
fn a_node_inside_an_instance_is_overridden_and_read_again() -> Outcome {
    let files = [
        ("leaf.tscn", LEAF),
        ("mid.tscn", MID),
        ("outer.tscn", OUTER),
    ];
    let game = prepared("compose-override", &files)?;
    let scene = "res://outer.tscn";
    let dot = "Held/Inner/Dot";
    let proposal = game.compose(
        scene,
        &[
            set(dot, "visible", PropertyValue::Bool(false)),
            set(
                dot,
                "material",
                PropertyValue::New("CanvasItemMaterial".into()),
            ),
            set(dot, "material:blend_mode", PropertyValue::Int(1)),
        ],
    )?;
    let saved = game.publish(&proposal)?;
    assert!(saved.contains("[editable path=\"Held\"]"), "{saved}");
    assert!(saved.contains("[editable path=\"Held/Inner\"]"), "{saved}");
    assert!(saved.contains("visible = false"), "{saved}");
    assert!(saved.contains("blend_mode = 1"), "{saved}");
    let seen = read(&game, scene, dot)?;
    assert_eq!(seen.from.as_deref(), Some("res://mid.tscn"));
    assert_eq!(held(&seen, "visible")?, ("false", true));
    assert_eq!(held(&seen, "material:blend_mode")?, ("1", true));
    // What the instanced scenes hold is theirs, and they are not written.
    assert_eq!(fs::read_to_string(game.project.join("leaf.tscn"))?, LEAF);
    assert_eq!(fs::read_to_string(game.project.join("mid.tscn"))?, MID);

    // A reset is what the instance says again, and leaves this file.
    let proposal = game.compose(
        scene,
        &[SceneEdit::Reset {
            node: dot.into(),
            property: "visible".into(),
        }],
    )?;
    let saved = game.publish(&proposal)?;
    assert!(!saved.contains("visible = false"), "{saved}");
    assert!(saved.contains("blend_mode = 1"), "{saved}");
    Ok(())
}
