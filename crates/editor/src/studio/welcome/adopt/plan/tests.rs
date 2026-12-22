//! The planner over typed data: no script file exists anywhere here.

use super::super::report::escaped;
use super::classes::Verdict;
use super::*;
use crate::studio::welcome::document::tests::{ENGINE, catalog};
use std::error::Error;
use visual::authoring::Authoring;
use visual::document::decode;

type Test = Result<(), Box<dyn Error>>;

fn file(path: &str) -> ScriptLink {
    ScriptLink::File {
        path: path.to_owned(),
        script: true,
        present: true,
    }
}

fn used(scene: &str, node: &str, class: Option<&str>, link: ScriptLink) -> ScriptUse {
    ScriptUse {
        scene: scene.to_owned(),
        node: node.to_owned(),
        class: class.map(str::to_owned),
        link,
        inherited: false,
    }
}

#[test]
fn one_class_is_shared_by_its_uses_and_names_do_not_collide() -> Test {
    let catalog = catalog(ENGINE)?;
    let player = file("res://actors/player.gd");
    let mut inherited = used("res://level.tscn", "Hero", None, player.clone());
    inherited.inherited = true;
    let mut uses = Vec::from([
        used(
            "res://b.tscn",
            ".",
            Some("Node2D"),
            file("res://ui/player.gd"),
        ),
        used(
            "res://c.tscn",
            ".",
            Some("Node2D"),
            file("res://x/node_2d.gd"),
        ),
        inherited,
        used("res://actors/player.tscn", ".", Some("Node2D"), player),
    ]);
    let (made, verdicts) = group(&uses, Some(&catalog));
    let names: Vec<&str> = made.iter().map(|made| made.name.as_str()).collect();
    assert_eq!(names, ["Player", "Player2", "Node2d2"]);
    let first: Vec<&Verdict> = verdicts.iter().take(2).map(|(_, held)| held).collect();
    assert_eq!(first, [&Verdict::Create(0), &Verdict::Shared(0)]);

    // The order the uses are read in changes nothing.
    uses.reverse();
    assert_eq!(group(&uses, Some(&catalog)).0, made);

    let classes: Vec<Class<'_>> = made.iter().map(Made::class).collect();
    let built = document::build(&catalog, &classes)?;
    let data = decode(std::str::from_utf8(&built.bytes)?).map_err(|_| "not decoded")?;
    let read = Authoring::restore(&data).map_err(|_| "not restored")?;
    assert_eq!(read.symbols().classes.len(), 3);
    assert!(read.symbols().functions.is_empty());
    Ok(())
}

/// A project whose one scene has `count` nodes, each with a script of its own.
fn crowded(root: &std::path::Path, count: usize) -> Test {
    let mut scripts = String::new();
    let mut nodes = String::from("\n[node name=\"Top\" type=\"Node2D\"]\n");
    for at in 0..count {
        let number = at.to_string();
        let file = ["s", &number, ".gd"].concat();
        std::fs::write(root.join(&file), "")?;
        scripts.push_str(&["\n[ext_resource type=\"Script\" path=\"res://", &file].concat());
        scripts.push_str(&["\" id=\"", &number, "\"]\n"].concat());
        nodes.push_str(
            &[
                "\n[node name=\"N",
                &number,
                "\" type=\"Node2D\" parent=\".\"]\n",
            ]
            .concat(),
        );
        nodes.push_str(&["script = ExtResource(\"", &number, "\")\n"].concat());
    }
    let scene = ["[gd_scene format=3]\n", &scripts, &nodes].concat();
    std::fs::write(root.join("main.tscn"), scene)?;
    std::fs::write(root.join("project.godot"), "config_version=5\n")?;
    Ok(())
}

#[test]
fn a_document_takes_so_many_classes_and_one_more_refuses_the_skeletons() -> Test {
    // Each class and the engine type it extends are declarations of the codec.
    const { assert!(MOST_CLASSES * 2 <= visual::semantic::MAX_SYMBOLS) };
    let catalog = catalog(ENGINE)?;
    let cancel = std::sync::atomic::AtomicBool::new(false);
    for (count, refused) in [(MOST_CLASSES, None), (MOST_CLASSES + 1, Some(TOO_MANY))] {
        let held = crate::storage::tests::Scratch::new()?;
        crowded(held.path(), count)?;
        let plan = Plan::inspect(held.path(), Some(&catalog), &cancel)?;
        assert_eq!(plan.classes().len(), count);
        assert_eq!(plan.refused(), refused);
        assert_eq!(plan.unfit(plan.initial()), refused);
        // The project can still be adopted without them.
        let without = Options {
            skeletons: false,
            ..plan.initial()
        };
        assert_eq!(plan.unfit(without), None);
    }
    Ok(())
}

#[test]
fn what_cannot_be_verified_stays_manual() -> Test {
    let catalog = catalog(ENGINE)?;
    let missing = ScriptLink::File {
        path: String::from("res://gone.gd"),
        script: true,
        present: false,
    };
    let two = file("res://two.gd");
    let uses = Vec::from([
        used("res://a.tscn", ".", Some("Node2D"), missing),
        used("res://a.tscn", "b", Some("Node2D"), two.clone()),
        used("res://a.tscn", "c", Some("Node3D"), two),
        used("res://a.tscn", "d", None, file("res://untyped.gd")),
        used(
            "res://a.tscn",
            "e",
            Some("Node2D"),
            ScriptLink::Opaque(String::from("SubResource(\"1\")")),
        ),
        used(
            "res://a.tscn",
            "f",
            Some("Sprite9D"),
            file("res://unknown.gd"),
        ),
    ]);
    let (made, verdicts) = group(&uses, Some(&catalog));
    assert!(made.is_empty());
    assert_eq!(verdicts.len(), 6);
    let manual = |held: &(_, Verdict)| matches!(held.1, Verdict::Manual(_));
    assert!(verdicts.iter().all(manual));

    let sound = Vec::from([used(
        "res://a.tscn",
        ".",
        Some("Node2D"),
        file("res://a.gd"),
    )]);
    assert!(group(&sound, None).0.is_empty());
    Ok(())
}

#[test]
fn text_from_a_project_stays_text_and_relative() {
    assert_eq!(
        escaped("a|b\n<img> *x* res://my_dir"),
        "a\\|b &lt;img&gt; \\*x\\* my\\_dir"
    );
    for outside in [
        "C:\\Users\\someone\\a.gd",
        "d:/games/a.tres",
        "see /home/someone/a",
        "\\\\server\\share",
    ] {
        assert_eq!(escaped(outside), "(a path outside the project)");
    }
    assert_eq!(escaped("uid://abc12"), "uid://abc12");
}
