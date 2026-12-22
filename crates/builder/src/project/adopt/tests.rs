//! What the inspection of a project says of it, and that it leaves it as it was. No program is
//! written: the scripts the scenes name are not there.

use super::*;
use std::fs;
use std::path::PathBuf;

type Outcome = Result<(), Box<dyn std::error::Error>>;

const PROJECT: &str = r#"config_version=5

[application]

config/name="Quest"
config/features=PackedStringArray("4.8", "Forward Plus")
run/main_scene="uid://main"

[autoload]

Music="*res://music.tscn"
Tally="res://tally.tres"
Broken=7

[input]

jump={}
"move up"={}

[layer_names]

2d_physics/layer_1="World"
2d_physics/layer_32="Last"
2d_physics/layer_33="Beyond"
3d_physics/layer_2="Enemies"
"#;

const HERO: &str = r#"[gd_scene load_steps=3 format=3 uid="uid://hero"]

[ext_resource type="Script" path="res://hero.gd" id="1"]
[ext_resource type="Script" path="res://kept.tres" id="2"]

[sub_resource type="Resource" id="S"]

[node name="Hero" type="CharacterBody2D"]
script = ExtResource("1")

[node name="Held" type="Node" parent="."]
script = ExtResource("2")

[node name="Odd" type="Node" parent="."]
script = SubResource("S")

[node name="Plain" type="Node" parent="."]
"#;

const MAIN: &str = r#"[gd_scene load_steps=2 format=3 uid="uid://main"]

[ext_resource type="PackedScene" uid="uid://hero" path="res://hero.tscn" id="1"]

[node name="Main" type="Node2D"]

[node name="First" parent="." instance=ExtResource("1")]

[node name="Held" parent="First" index="0"]
visible = false

[node name="Second" parent="." instance=ExtResource("1")]
script = null
"#;

fn project(name: &str, files: &[(&str, &str)]) -> io::Result<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/adoption")
        .join(name);
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    fs::create_dir_all(&root)?;
    for (file, text) in files {
        let path = root.join(file);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, text)?;
    }
    Ok(root)
}

/// Every folder and file under `root`, with the bytes of each file.
fn everything(root: &Path) -> io::Result<Vec<(PathBuf, Option<Vec<u8>>)>> {
    let mut held = Vec::new();
    let mut folders = Vec::from([root.to_path_buf()]);
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder)? {
            let path = entry?.path();
            if path.is_dir() {
                folders.push(path.clone());
                held.push((path, None));
            } else {
                let bytes = fs::read(&path)?;
                held.push((path, Some(bytes)));
            }
        }
    }
    held.sort();
    Ok(held)
}

fn used(scene: &str, node: &str, class: Option<&str>, link: ScriptLink) -> ScriptUse {
    ScriptUse {
        scene: scene.into(),
        node: node.into(),
        class: class.map(String::from),
        link,
        inherited: false,
    }
}

fn file(path: &str, script: bool, present: bool) -> ScriptLink {
    ScriptLink::File {
        path: path.into(),
        script,
        present,
    }
}

#[test]
fn a_project_is_told_whole_and_left_byte_for_byte() -> Outcome {
    let root = project(
        "whole",
        &[
            ("project.godot", PROJECT),
            ("main.tscn", MAIN),
            ("hero.tscn", HERO),
            ("music.tscn", "[gd_scene format=3]\n"),
            ("kept.tres", "[gd_resource type=\"Resource\" format=3]\n"),
            ("broken.tscn", "[gd_scene format=3\n"),
            ("old.scn", "RSRC"),
            ("mesh.res", "RSRC"),
            ("addons/x/x.gdextension", "not read"),
        ],
    )?;
    let before = everything(&root)?;
    let report = AdoptionReport::inspect(&root, &AtomicBool::new(false))?;
    assert_eq!(everything(&root)?, before);

    assert_eq!(report.name(), "Quest");
    assert_eq!(report.features(), ["4.8", "Forward Plus"]);
    assert_eq!(report.version(), &DeclaredVersion::Supported);
    assert_eq!(report.main_scene(), Some("res://main.tscn"));
    assert_eq!(report.actions(), ["jump", "move up"]);
    let autoload = |name: &str, path: &str, singleton| Autoload {
        name: name.into(),
        path: path.into(),
        singleton,
    };
    assert_eq!(
        report.autoloads(),
        [
            autoload("Music", "res://music.tscn", true),
            autoload("Tally", "res://tally.tres", false),
        ]
    );
    let layer = |number, name: &str| Layer {
        number,
        name: name.into(),
    };
    assert_eq!(report.layers_2d(), [layer(1, "World"), layer(32, "Last")]);
    assert_eq!(report.layers_3d(), [layer(2, "Enemies")]);
    assert_eq!(report.extensions(), ["res://addons/x/x.gdextension"]);
    assert_eq!(
        report.scenes(),
        ["res://hero.tscn", "res://main.tscn", "res://music.tscn"]
    );
    assert_eq!(report.binary_scenes(), ["res://old.scn"]);
    assert_eq!(report.resources(), ["res://kept.tres", "res://mesh.res"]);

    let hero = "res://hero.tscn";
    let opaque = ScriptLink::Opaque("SubResource(\"S\")".into());
    let inherited = ScriptUse {
        inherited: true,
        ..used(
            "res://main.tscn",
            "First",
            None,
            file("res://hero.gd", true, false),
        )
    };
    let within = ScriptUse {
        node: "First/Held".into(),
        link: file("res://kept.tres", false, true),
        ..inherited.clone()
    };
    assert_eq!(
        report.scripts(),
        [
            used(
                hero,
                ".",
                Some("CharacterBody2D"),
                file("res://hero.gd", true, false)
            ),
            used(
                hero,
                "Held",
                Some("Node"),
                file("res://kept.tres", false, true)
            ),
            used(hero, "Odd", Some("Node"), opaque),
            inherited,
            within,
        ]
    );
    let told = report.leftovers();
    assert!(told.iter().any(|held| held.path == hero && held.line == 3));
    assert!(
        told.iter()
            .any(|held| held.path == "res://old.scn" && held.line == 0)
    );
    assert!(report.partial());
    assert!(report.problems().iter().any(|held| matches!(
        held,
        Problem::Unread { path, .. } if path == "res://broken.tscn"
    )));
    assert!(report.problems().contains(&Problem::Setting {
        key: "autoload/Broken".into(),
        line: 13
    }));
    assert_eq!(report.problems().len(), 2);
    Ok(())
}

#[test]
fn the_leftovers_are_those_of_the_admission_of_a_project() -> Outcome {
    let settings = "config_version=5\n\n[editor_plugins]\n\nenabled=PackedStringArray(\"res://addons/tool/plugin.cfg\")\n";
    let root = project(
        "leftovers",
        &[
            ("project.godot", settings),
            ("hero.tscn", HERO),
            ("addons/tool/plugin.cfg", "[plugin]\n"),
            ("old.scn", "RSRC"),
        ],
    )?;
    let idle = AtomicBool::new(false);
    let report = AdoptionReport::inspect(&root, &idle)?;
    assert_eq!(report.leftovers(), legacy::scan(&root, &idle)?);
    let plugin = report
        .leftovers()
        .iter()
        .find(|held| held.path == "res://addons/tool/plugin.cfg")
        .ok_or("the plugin is not told")?;
    assert_eq!(
        (plugin.line, plugin.why),
        (0, "an enabled plugin of the Godot editor")
    );
    Ok(())
}

#[test]
fn what_a_project_does_not_say_is_not_made_up() -> Outcome {
    let settings = "[application]\n\nconfig/features=PackedStringArray(\"4.7\")\nrun/main_scene=\"uid://gone\"\n";
    let root = project("bare", &[("project.godot", settings)])?;
    let report = AdoptionReport::inspect(&root, &AtomicBool::new(false))?;
    assert_eq!(report.name(), "bare");
    assert_eq!(report.version(), &DeclaredVersion::Other("4.7".into()));
    assert_eq!(report.main_scene(), Some("uid://gone"));
    assert!(!report.partial() && report.problems().is_empty());
    Ok(())
}

#[test]
fn without_readable_settings_there_is_no_report() -> Outcome {
    let idle = AtomicBool::new(false);
    let empty = project("empty", &[])?;
    let told = AdoptionReport::inspect(&empty, &idle);
    assert!(matches!(told, Err(AdoptError::NoProject)));
    let broken = project("broken", &[("project.godot", "[application\n")])?;
    let told = AdoptionReport::inspect(&broken, &idle);
    assert!(matches!(told, Err(AdoptError::Settings(_))));
    let told = AdoptionReport::inspect(&broken, &AtomicBool::new(true));
    assert!(matches!(told, Err(AdoptError::Cancelled)));
    Ok(())
}
