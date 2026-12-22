use super::migrate::migration;
use super::scenes::Scenes;
use super::text::{Text, unquoted};
use compiler::{Contract, Kept, Relied, Seen, Sort};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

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
fn a_changed_library_tells_what_each_scene_would_say() -> Outcome {
    let root = folder("migration")?;
    fs::write(root.join("hero.tscn"), HERO)?;
    fs::write(root.join("level.tscn"), LEVEL)?;
    // A file of an old project that the program never runs: only the names in its text matter.
    fs::write(root.join("hero.gd"), "# Hero\n# speed\n")?;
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
    assert_eq!(
        made.mentions,
        ["res://hero.gd:1: Hero", "res://hero.gd:2: speed"]
    );
    // Once the files say the new names there is nothing left to do.
    for edit in &made.edits {
        fs::write(&edit.path, &edit.after)?;
    }
    assert!(migration(&root, (&before(), &after()), &cancel)?.is_empty());
    assert!(migration(&root, (&after(), &after()), &cancel)?.is_empty());
    Ok(())
}

#[test]
fn a_contract_reads_back_what_it_wrote() {
    let held = before();
    assert_eq!(Contract::parse(&held.text()), Some(held));
    assert_eq!(Contract::parse("something else"), None);
}

#[test]
fn the_settings_of_a_project_say_its_actions_and_its_windows_presets() -> Outcome {
    let root = folder("settings")?;
    let project = "config_version=5\n\n[input]\n\njump={\n\"deadzone\": 0.5,\n\"events\": []\n}\nmove_left={}\n";
    fs::write(root.join("project.godot"), project)?;
    let presets = "[preset.0]\nname=\"Game\"\nplatform=\"Windows Desktop\"\nexport_path=\"out/game.exe\"\n[preset.0.options]\ncustom_template/debug=\"C:/t.exe\"\n[preset.1]\nname=\"Web\"\nplatform=\"Web\"\n";
    fs::write(root.join("export_presets.cfg"), presets)?;
    assert_eq!(super::actions(&root)?, ["jump", "move_left"]);
    let held = super::presets(&root)?;
    let [game] = held.as_slice() else {
        return Err("another number of presets".into());
    };
    assert_eq!(game.name, "Game");
    assert_eq!(game.output, "out/game.exe");
    assert_eq!(game.templates, ["C:/t.exe", ""]);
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

/// A stand-in for the engine: a script that does `body` in the project, which
/// is its third argument.
fn engine(root: &Path, body: &str) -> std::io::Result<PathBuf> {
    let engine = root.join("engine.cmd");
    fs::write(&engine, ["@echo off\r\n", body].concat())?;
    Ok(engine)
}

const COUNTED: &str = ">> \"%~3\\tries\" echo launch\r\n";
const PREPARED: &str = "mkdir \"%~3\\.godot\\imported\" 2>nul\r\n";

fn tries(root: &Path) -> std::io::Result<usize> {
    Ok(fs::read_to_string(root.join("tries"))?.lines().count())
}

#[test]
fn a_partial_import_directory_is_not_a_completion_witness() -> Outcome {
    let root = folder("unimported")?;
    let cache = root.join(".godot");
    fs::create_dir_all(cache.join("imported"))?;
    assert!(super::never_imported(&root));
    let engine = engine(&root, &[COUNTED, "exit /b 0\r\n"].concat())?;
    let stopped = super::import(&engine, &root, &AtomicBool::new(true));
    assert!(matches!(&stopped, Err(error) if error.kind() == ErrorKind::Interrupted));
    assert!(!root.join("tries").exists(), "a stopped import started");
    assert!(super::never_imported(&root));

    super::import(&engine, &root, &AtomicBool::new(false))?;
    assert_eq!(tries(&root)?, 1);
    assert!(!super::never_imported(&root));
    fs::remove_dir_all(cache.join("imported"))?;
    assert!(super::never_imported(&root));
    Ok(())
}

/// Godot can crash once its work is done: asked again, it has nothing left.
#[test]
fn an_import_the_engine_ends_badly_is_asked_once_more() -> Outcome {
    let root = folder("import-again")?;
    let once = "if exist \"%~3\\tried\" exit /b 0\r\ntype nul > \"%~3\\tried\"\r\nexit /b 1\r\n";
    let engine = engine(&root, &[COUNTED, PREPARED, once].concat())?;
    super::import(&engine, &root, &AtomicBool::new(false))?;
    assert_eq!(tries(&root)?, 2);
    assert!(!super::never_imported(&root));
    Ok(())
}

#[test]
fn an_import_that_fails_twice_leaves_no_completion_witness() -> Outcome {
    let root = folder("import-twice-bad")?;
    let engine = engine(&root, &[COUNTED, PREPARED, "exit /b 1\r\n"].concat())?;
    assert!(super::import(&engine, &root, &AtomicBool::new(false)).is_err());
    assert_eq!(tries(&root)?, 2);
    assert!(super::never_imported(&root));
    Ok(())
}

#[test]
fn a_completion_record_of_another_is_neither_trusted_nor_replaced() -> Outcome {
    let root = folder("import-foreign")?;
    let cache = root.join(".godot");
    fs::create_dir_all(cache.join("imported"))?;
    let record = cache.join("frameworks-import-ready");
    let engine = engine(&root, &[COUNTED, "exit /b 0\r\n"].concat())?;
    for held in ["mine", "a record longer than the one Frameworks writes"] {
        fs::write(&record, held)?;
        assert!(super::never_imported(&root));
        assert!(super::import(&engine, &root, &AtomicBool::new(false)).is_err());
        assert!(!root.join("tries").exists());
        assert_eq!(fs::read_to_string(&record)?, held);
    }
    fs::remove_file(&record)?;
    super::import(&engine, &root, &AtomicBool::new(false))?;
    assert!(!super::never_imported(&root));
    Ok(())
}

/// Godot ends well after an import that lost a file: its words and its record say so.
#[test]
fn an_import_that_lost_a_file_is_not_taken_for_done() -> Outcome {
    let root = folder("import-lost")?;
    let said = "echo ERROR: Error importing 'res://dot.svg'. 1>&2\r\nexit /b 0\r\n";
    let loud = engine(&root, &[COUNTED, PREPARED, said].concat())?;
    assert!(super::import(&loud, &root, &AtomicBool::new(false)).is_err());
    assert_eq!(tries(&root)?, 1);
    assert!(super::never_imported(&root));
    // A silent run whose record says the file is not valid is refused too.
    fs::write(root.join("dot.svg"), "not an svg")?;
    let record = "[remap]\n\nimporter=\"texture\"\nvalid=false\n";
    fs::write(root.join("dot.svg.import"), record)?;
    let silent = engine(&root, "exit /b 0\r\n")?;
    let refused = super::import(&silent, &root, &AtomicBool::new(false));
    assert!(matches!(&refused, Err(error) if error.to_string().contains("dot.svg")));
    assert!(super::never_imported(&root));
    // Once the record is repaired the same run is done.
    fs::write(
        root.join("dot.svg.import"),
        "[remap]\n\nimporter=\"texture\"\nvalid=true\n",
    )?;
    super::import(&silent, &root, &AtomicBool::new(false))?;
    assert!(!super::never_imported(&root));
    Ok(())
}

/// A warning says nothing of a lost file: one run is enough to take it for done.
#[test]
fn a_warning_of_the_engine_does_not_refuse_the_import() -> Outcome {
    let root = folder("import-warned")?;
    let warned = "echo WARNING: a texture was rescaled 1>&2\r\nexit /b 0\r\n";
    let engine = engine(&root, &[COUNTED, PREPARED, warned].concat())?;
    super::import(&engine, &root, &AtomicBool::new(false))?;
    assert_eq!(tries(&root)?, 1);
    assert!(!super::never_imported(&root));
    Ok(())
}

/// Words that did not fit cannot say that nothing was lost, on either stream.
#[test]
fn an_answer_too_long_to_keep_is_not_read_as_done() -> Outcome {
    for (name, redirect) in [("import-long-out", ""), ("import-long-err", " 1>&2")] {
        let root = folder(name)?;
        fs::write(
            root.join("said.txt"),
            "a line of no matter\r\n".repeat(1 << 16),
        )?;
        let said = ["type \"%~3\\said.txt\"", redirect, "\r\nexit /b 0\r\n"].concat();
        let engine = engine(&root, &[COUNTED, PREPARED, &said].concat())?;
        let refused = super::import(&engine, &root, &AtomicBool::new(false));
        assert!(
            matches!(&refused, Err(error) if error.to_string().contains("truncated")),
            "{name}: {refused:?}"
        );
        assert_eq!(tries(&root)?, 1);
        assert!(super::never_imported(&root));
    }
    Ok(())
}

/// Godot does not try an invalid file again by itself: the mark is taken off
/// for it, and put back when Godot did not write the record anew.
#[test]
fn a_file_marked_invalid_is_offered_again_and_stays_marked_when_not_tried() -> Outcome {
    let root = folder("import-retried")?;
    let record = root.join("dot.svg.import");
    let marked = "[remap]\n\nimporter=\"texture\"\nuid=\"uid://dot\"\nvalid=false\n";
    fs::write(root.join("dot.svg"), "repaired")?;
    fs::write(&record, marked)?;
    let looking = "findstr valid \"%~3\\dot.svg.import\" >nul && exit /b 0\r\n\
                   >> \"%~3\\offered\" echo once\r\nexit /b 0\r\n";
    let engine = engine(&root, &[COUNTED, PREPARED, looking].concat())?;
    assert!(super::import(&engine, &root, &AtomicBool::new(false)).is_err());
    assert!(root.join("offered").exists(), "the mark was still there");
    assert_eq!(fs::read_to_string(&record)?, marked);
    assert!(super::never_imported(&root));
    Ok(())
}

/// The record of the version that trusted an exit code is not trusted any more.
#[test]
fn the_record_of_the_earlier_proof_is_dropped_and_the_import_redone() -> Outcome {
    let root = folder("import-old-proof")?;
    let cache = root.join(".godot");
    fs::create_dir_all(cache.join("imported"))?;
    fs::write(
        cache.join("frameworks-import-ready"),
        "Frameworks first import 1\n",
    )?;
    assert!(super::never_imported(&root));
    let engine = engine(&root, &[COUNTED, "exit /b 0\r\n"].concat())?;
    super::import(&engine, &root, &AtomicBool::new(false))?;
    assert_eq!(tries(&root)?, 1);
    assert!(!super::never_imported(&root));
    Ok(())
}

#[cfg(windows)]
#[test]
fn an_import_stopped_before_it_starts_launches_nothing() -> Outcome {
    let root = folder("import-stopped-before")?;
    let engine = engine(&root, COUNTED)?;
    let result = super::import(&engine, &root, &AtomicBool::new(true));
    assert!(matches!(&result, Err(error) if error.kind() == ErrorKind::Interrupted));
    assert!(!root.join("tries").exists());
    Ok(())
}

#[test]
fn stopping_an_import_does_not_start_another_process() -> Outcome {
    let root = folder("import-stopped-in-flight")?;
    let held = [COUNTED, PREPARED, ":hold\r\ngoto hold\r\n"].concat();
    let engine = engine(&root, &held)?;
    let cancel = AtomicBool::new(false);
    let result = std::thread::scope(|scope| {
        let worker = scope.spawn(|| super::import(&engine, &root, &cancel));
        let started = Instant::now();
        while !root.join(".godot/imported").is_dir() && started.elapsed() < Duration::from_secs(10)
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        cancel.store(true, Ordering::Release);
        worker.join()
    });
    let result = result.map_err(|_| "the import thread failed")?;
    assert!(matches!(&result, Err(error) if error.kind() == ErrorKind::Interrupted));
    assert_eq!(tries(&root)?, 1);
    assert!(super::never_imported(&root));
    Ok(())
}
