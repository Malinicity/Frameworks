//! The planner over typed data: no script file exists anywhere here.

use super::super::report::escaped;
use super::classes::Verdict;
use super::*;
use crate::studio::welcome::document::tests::{ENGINE, catalog};
use crate::studio::welcome::document::{self, Class};
use std::error::Error;
use std::sync::atomic::AtomicBool;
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

/// A plan with the classes of typed uses. Only the settings of a bare project
/// are read; the classes come from the uses built by the caller.
fn planned(catalog: &Catalog, uses: &[ScriptUse]) -> Result<Plan, Box<dyn Error>> {
    let held = crate::storage::tests::Scratch::new()?;
    std::fs::write(held.path().join("project.godot"), "config_version=5\n")?;
    let cancel = AtomicBool::new(false);
    let mut plan = Plan::inspect(held.path(), Some(catalog), &cancel)?;
    plan.classes = group(uses, Some(catalog)).0;
    plan.refused = classes::refusal(&plan.classes, Some(catalog));
    Ok(plan)
}

/// A plan with the classes of two typed uses.
pub(in crate::studio::welcome::adopt) fn with_classes(
    catalog: &Catalog,
) -> Result<Plan, Box<dyn Error>> {
    let uses = [
        used("res://a.tscn", ".", Some("Node2D"), file("res://hero.gd")),
        used("res://b.tscn", ".", Some("Node3D"), file("res://door.gd")),
    ];
    planned(catalog, &uses)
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
    let file = std::path::Path::new(DOCUMENT);
    let built = document::build(Some(&catalog), file, &classes)?;
    let data = decode(std::str::from_utf8(&built.bytes)?).map_err(|_| "not decoded")?;
    let read = Authoring::restore(&data).map_err(|_| "not restored")?;
    assert_eq!(read.symbols().classes.len(), 3);
    assert!(read.symbols().functions.is_empty());
    Ok(())
}

/// The uses of `count` nodes of one scene, each with a script of its own.
fn crowded(count: usize) -> Vec<ScriptUse> {
    let uses = (0..count).map(|at| {
        let number = at.to_string();
        let node = ["N", &number].concat();
        let script = file(&["res://s", &number, ".gd"].concat());
        used("res://main.tscn", &node, Some("Node2D"), script)
    });
    uses.collect()
}

#[test]
fn a_document_takes_so_many_classes_and_one_more_refuses_the_skeletons() -> Test {
    // Each class and the engine type it extends are declarations of the codec.
    const { assert!(MOST_CLASSES * 2 <= visual::semantic::MAX_SYMBOLS) };
    let catalog = catalog(ENGINE)?;
    for (count, refused) in [(MOST_CLASSES, None), (MOST_CLASSES + 1, Some(TOO_MANY))] {
        let plan = planned(&catalog, &crowded(count))?;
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

#[test]
fn a_row_without_a_detail_adds_no_separator() -> Test {
    let held = crate::storage::tests::Scratch::new()?;
    let settings = "config_version=5\n\n[editor_plugins]\n\nenabled=PackedStringArray(\"res://addons/x/plugin.cfg\")\n\n[layer_names]\n\n2d_physics/layer_1=\"world\"\n";
    std::fs::write(held.path().join("project.godot"), settings)?;
    std::fs::create_dir_all(held.path().join("addons").join("x"))?;
    let plugin = held.path().join("addons").join("x").join("plugin.cfg");
    std::fs::write(plugin, "[plugin]\n")?;
    let plan = Plan::inspect(held.path(), None, &AtomicBool::new(false))?;

    let options = plan.initial();
    let found = plan
        .rows()
        .iter()
        .find(|row| row.title == "res://addons/x/plugin.cfg")
        .ok_or("no finding")?;
    assert!(found.detail.is_empty());
    let status = found.status(options).ok_or("no status")?;
    let written = String::from_utf8(super::super::report::markdown(&plan, options))?;
    let item = ["\n- addons/x/plugin.cfg — ", status, "\n"].concat();
    assert!(written.contains(&item), "{written}");
    assert_eq!(found.caption(), "Findings");

    // A row with a detail keeps it, in the report and on screen.
    assert!(
        written.contains("\n- world — 2D physics layer 1\n"),
        "{written}"
    );
    let layer = plan.rows().iter().find(|row| row.title == "world");
    let caption = layer.map(Row::caption);
    assert_eq!(
        caption.as_deref(),
        Some("Physics layers · 2D physics layer 1")
    );
    Ok(())
}
