use super::migrate::{mentions, migration};
use super::scenes::{Origin, Scenes};
use super::text::{Text, unquoted};
use compiler::{Contract, Kept, Relied, Seen, Sort};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

mod imports;

/// A folder of its own for one test, empty when it begins.
fn folder(name: &str) -> std::io::Result<PathBuf> {
    let root = std::env::temp_dir().join(["frameworks-project-", name].concat());
    if root.exists() {
        fs::remove_dir_all(&root)?;
    }
    fs::create_dir_all(&root)?;
    Ok(root)
}

type Outcome = Result<(), Box<dyn std::error::Error>>;

const HERO: &str = r#"[gd_scene load_steps=3 format=3 uid="uid://hero"]

[ext_resource type="Script" path="res://hero.gd" id="1_x"]

[sub_resource type="Perk" id="Perk_1"]
power = 3

[node name="Hero" type="Hero"]
speed = 320
stance = 2
title = "Say \"hi\"
twice"
gone = [1, {
"a": 2
}]
script = ExtResource("1_x")

[node name="Hat" type="Sprite2D" parent="."]

[connection signal="hurt" from="." to="." method="on_hurt"]
[connection signal="tree_entered" from="." to="." method="left"]
"#;

const LEVEL: &str = "[gd_scene format=3]\r\n\r\n[ext_resource type=\"PackedScene\" uid=\"uid://hero\" path=\"res://moved.tscn\" id=\"2\"]\r\n\r\n[node name=\"Level\" type=\"Node2D\"]\r\n\r\n[node name=\"First\" parent=\".\" instance=ExtResource(\"2\")]\r\nspeed = 10\r\n\r\n[node name=\"Hat\" parent=\"First\" index=\"0\"]\r\nvisible = false\r\n";

fn property(id: u32, name: &str, kept: Kept) -> Seen {
    Seen {
        id: (1, id),
        name: name.into(),
        sort: Sort::Property(kept),
    }
}

fn member(id: u32, name: &str, sort: Sort) -> Seen {
    let name = name.into();
    Seen {
        id: (1, id),
        name,
        sort,
    }
}

fn class(id: u32, name: &str, base: &str, members: Vec<Seen>) -> Relied {
    Relied {
        id: (1, id),
        name: name.into(),
        base: base.into(),
        members,
    }
}

fn before() -> Contract {
    let hero = vec![
        property(2, "speed", Kept::Whole),
        property(3, "stance", Kept::Cases(vec![(7, 0), (8, 1), (9, 2)])),
        property(4, "gone", Kept::Other("list".into())),
        property(5, "title", Kept::Text),
        member(6, "hurt", Sort::Signal),
        member(10, "on_hurt", Sort::Method),
        member(11, "left", Sort::Method),
    ];
    Contract {
        classes: vec![
            class(1, "Hero", "Node2D", hero),
            class(
                20,
                "Perk",
                "Resource",
                vec![property(21, "power", Kept::Whole)],
            ),
        ],
    }
}

fn after() -> Contract {
    let hero = vec![
        property(2, "pace", Kept::Real),
        property(3, "stance", Kept::Cases(vec![(9, 0), (7, 1)])),
        property(5, "title", Kept::Name),
        member(6, "wounded", Sort::Signal),
        member(10, "on_hurt", Sort::Method),
    ];
    Contract {
        classes: vec![class(1, "Champion", "Node2D", hero)],
    }
}

#[test]
fn a_text_gives_its_parts_and_keeps_the_rest() -> Outcome {
    let text = Text::read(HERO.into()).map_err(|_| "unread")?;
    let hero = text.sections.iter().find(|held| text.tag(held) == "node");
    let hero = hero.ok_or("no node")?;
    assert_eq!(text.named(hero, "type").as_deref(), Some("Hero"));
    let title = text.value(hero, "title").and_then(unquoted);
    assert_eq!(title.as_deref(), Some("Say \"hi\"\ntwice"));
    assert_eq!(text.edited(Vec::new()), HERO);
    for broken in ["[node name=\"A\"", "a = \"x", "a = (1", "a = 1)", "word\n"] {
        assert!(Text::read(broken.into()).is_err(), "{broken}");
    }
    Ok(())
}

#[test]
fn a_connection_with_binds_is_read_as_godot_writes_it() -> Outcome {
    let line = "[connection signal=\"pressed\" from=\"Pull\" to=\"Runner\" method=\"post_event\" binds= [\"Pull\"]]\n";
    let text = Text::read(line.into()).map_err(|_| "unread")?;
    let held = text.sections.last().ok_or("no section")?;
    let binds = text
        .attribute(held, "binds")
        .map(|entry| text.at(&entry.value));
    assert_eq!(binds, Some("[\"Pull\"]"));
    assert_eq!(text.named(held, "method").as_deref(), Some("post_event"));
    Ok(())
}

#[test]
fn a_scene_says_the_class_of_every_node_through_those_it_is_made_of() -> Outcome {
    let root = folder("scenes")?;
    fs::write(root.join("hero.tscn"), HERO)?;
    fs::write(root.join("level.tscn"), LEVEL)?;
    fs::write(root.join("broken.tres"), "[gd_resource")?;
    fs::write(root.join("old.scn"), "RSRC")?;
    let scenes = Scenes::read(&root, &AtomicBool::new(false))?;
    let assets = scenes.assets();
    let level = assets.iter().find(|held| held.path == "res://level.tscn");
    let nodes = &level.ok_or("no level")?.nodes;
    let said = |path: &str| {
        let node = nodes.iter().find(|node| node.path == path)?;
        let held = node.held.as_ref()?;
        Some((held.class.as_str(), held.script.as_deref()))
    };
    assert_eq!(said("."), Some(("Node2D", None)));
    // The scene was moved: its identity leads to where it is.
    assert_eq!(said("First"), Some(("Hero", Some("res://hero.gd"))));
    assert_eq!(said("First/Hat"), Some(("Sprite2D", None)));
    assert_eq!(scenes.using("Hero").len(), 2);
    assert_eq!(scenes.broken.len(), 1);
    assert_eq!(scenes.binary, ["res://old.scn"]);
    Ok(())
}

#[test]
fn a_scene_says_which_nodes_it_writes_whole_instances_or_only_changes() -> Outcome {
    let root = folder("origins")?;
    fs::write(root.join("hero.tscn"), HERO)?;
    fs::write(root.join("level.tscn"), LEVEL)?;
    // Its root inherits a scene, and one node is left to be loaded later.
    let heir = "[gd_scene format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://level.tscn\" id=\"1\"]\n\n[node name=\"Heir\" instance=ExtResource(\"1\")]\n\n[node name=\"First\" parent=\".\" index=\"0\"]\n\n[node name=\"Later\" parent=\".\" instance_placeholder=\"res://hero.tscn\"]\n";
    fs::write(root.join("heir.tscn"), heir)?;
    let assets = Scenes::read(&root, &AtomicBool::new(false))?.assets();
    let written = |file: &str| {
        let held = assets.iter().find(|held| held.path == file);
        let nodes = held.into_iter().flat_map(|held| held.nodes.iter());
        nodes
            .map(|node| (node.path.as_str(), node.origin.clone()))
            .collect::<Vec<_>>()
    };
    let instance = |scene: &str| Origin::Instance(scene.into());
    assert_eq!(
        written("res://level.tscn"),
        [
            (".", Origin::Here),
            // The scene was moved: its identity leads to where it is.
            ("First", instance("res://hero.tscn")),
            ("First/Hat", Origin::Within),
        ]
    );
    assert_eq!(
        written("res://heir.tscn"),
        [
            (".", instance("res://level.tscn")),
            ("First", Origin::Within),
            ("Later", instance("res://hero.tscn")),
        ]
    );
    Ok(())
}

#[test]
fn a_changed_library_tells_what_each_scene_would_say() -> Outcome {
    let root = folder("migration")?;
    fs::write(root.join("hero.tscn"), HERO)?;
    fs::write(root.join("level.tscn"), LEVEL)?;
    let cancel = AtomicBool::new(false);
    let made = migration(&root, (&before(), &after()), &cancel)?;
    let edited = |name: &str| {
        let held = made.edits.iter().find(|edit| edit.path.ends_with(name));
        held.map(|edit| edit.after.as_str())
    };
    let hero = edited("hero.tscn").ok_or("the hero is the same")?;
    for line in [
        "[sub_resource type=\"Resource\" id=\"Perk_1\"]",
        "[node name=\"Hero\" type=\"Champion\"]",
        "pace = 320.0",
        "stance = 0",
        "title = &\"Say \\\"hi\\\"\ntwice\"",
        "[connection signal=\"wounded\" from=\".\" to=\".\" method=\"on_hurt\"]",
    ] {
        assert!(hero.contains(line), "missing {line} in\n{hero}");
    }
    for line in ["power", "gone", "\"a\": 2", "tree_entered"] {
        assert!(!hero.contains(line), "kept {line} in\n{hero}");
    }
    // Nothing else changed, not even the ends of the lines.
    let level = edited("level.tscn").ok_or("the level is the same")?;
    assert_eq!(level, LEVEL.replace("speed = 10", "pace = 10.0"));
    assert!(
        made.uses
            .iter()
            .any(|held| held.proposed.is_none() && held.held.starts_with("gone"))
    );
    // A file of an old project that the program never runs: only the names in its text matter.
    let mut named = Vec::new();
    let text = "# Hero\n# speedy\n# speed\n";
    mentions("res://hero.gd", text, &["Hero", "speed"], &mut named);
    assert_eq!(named, ["res://hero.gd:1: Hero", "res://hero.gd:3: speed"]);
    // Once the files say the new names there is nothing left to do.
    for edit in &made.edits {
        fs::write(&edit.path, &edit.after)?;
    }
    assert!(migration(&root, (&before(), &after()), &cancel)?.is_empty());
    assert!(migration(&root, (&after(), &after()), &cancel)?.is_empty());
    Ok(())
}

#[test]
fn a_class_declared_again_keeps_its_nodes_and_their_values() -> Outcome {
    let root = folder("migration-again")?;
    fs::write(root.join("hero.tscn"), HERO)?;
    let cancel = AtomicBool::new(false);
    // Deleted and declared anew: every identity is another, every name the same.
    let mut again = before();
    for class in &mut again.classes {
        class.id.0 += 1;
        for member in &mut class.members {
            member.id.0 += 1;
        }
    }
    let made = migration(&root, (&before(), &again), &cancel)?;
    assert!(made.is_empty(), "{made:?}");
    // What the new class does not have is lost, and nothing else is.
    for class in &mut again.classes {
        class.members.retain(|member| member.name != "gone");
    }
    let made = migration(&root, (&before(), &again), &cancel)?;
    let held: Vec<&str> = made.uses.iter().map(|held| held.held.as_str()).collect();
    assert_eq!(held.len(), 1, "{made:?}");
    assert!(held.iter().all(|held| held.starts_with("gone")), "{held:?}");
    Ok(())
}

#[test]
fn a_contract_reads_back_what_it_wrote() {
    let held = before();
    assert_eq!(Contract::parse(&held.text()), Some(held));
    assert_eq!(Contract::parse("something else"), None);
}

#[test]
fn the_settings_of_a_project_say_its_actions_and_its_linux_presets() -> Outcome {
    let root = folder("settings")?;
    let project = "config_version=5\n\n[input]\n\njump={\n\"deadzone\": 0.5,\n\"events\": []\n}\nmove_left={}\n";
    fs::write(root.join("project.godot"), project)?;
    let presets = "[preset.0]\nname=\"Game\"\nplatform=\"Linux\"\nexport_path=\"out/game.x86_64\"\nexclude_filter=\"*.fwdoc\"\n[preset.0.options]\ncustom_template/debug=\"/opt/t.x86_64\"\n[preset.1]\nname=\"Web\"\nplatform=\"Web\"\n";
    fs::write(root.join("export_presets.cfg"), presets)?;
    assert_eq!(super::actions(&root)?, ["jump", "move_left"]);
    let held = super::presets(&root)?;
    let [game] = held.as_slice() else {
        return Err("another number of presets".into());
    };
    assert_eq!(game.name, "Game");
    assert_eq!(game.output, "out/game.x86_64");
    assert_eq!(game.templates, ["/opt/t.x86_64", ""]);
    assert_eq!(game.include_filter, "");
    assert_eq!(game.exclude_filter, "*.fwdoc");
    Ok(())
}

#[test]
fn what_could_not_be_read_stops_a_change_that_is_not_compatible_and_only_that() -> Outcome {
    let root = folder("migration-unread")?;
    fs::write(root.join("art.res"), [0_u8, 1, 2])?;
    let cancel = AtomicBool::new(false);
    // Nothing changed: a file in a form that cannot be read asks nothing.
    assert!(migration(&root, (&before(), &before()), &cancel)?.is_empty());
    // What is only added leaves every file as it was.
    let mut grown = before();
    let added = grown.classes.first().cloned().ok_or("no class")?;
    grown.classes.push(Relied {
        id: (1, 9_999),
        name: "Added".into(),
        ..added
    });
    assert!(migration(&root, (&before(), &grown), &cancel)?.is_empty());
    let made = migration(&root, (&before(), &after()), &cancel)?;
    assert!(made.blocked() && !made.is_empty(), "{made:?}");
    assert_eq!(made.unread, ["res://art.res"]);
    assert!(made.edits.is_empty());
    // A scene Godot did not write is as unknown as a binary one.
    fs::remove_file(root.join("art.res"))?;
    fs::write(root.join("broken.tscn"), "[gd_scene format=3]\n[node name=")?;
    let made = migration(&root, (&before(), &after()), &cancel)?;
    assert!(made.blocked(), "{made:?}");
    Ok(())
}
