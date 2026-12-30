use super::*;
use std::io;

type Made<T> = Result<T, Box<dyn std::error::Error>>;

mod removal;
mod rewrite;

fn project(name: &str, files: &[(&str, &str)]) -> Made<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(name);
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    for (file, text) in files {
        let path = root.join(file);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, text)?;
    }
    Ok(root)
}

fn pair(from: &str, to: &str) -> Vec<(String, String)> {
    vec![(from.to_owned(), to.to_owned())]
}

#[test]
fn a_file_moves_with_the_sidecars_that_exist_beside_it() -> Made<()> {
    let root = project(
        "builder-unit-moves-sidecars",
        &[
            ("a/one.png", "pixels"),
            ("a/one.png.import", "uid=\"uid://abc\"\n"),
            ("a/one.png.uid", "uid://abc\n"),
            ("b/keep.txt", ""),
        ],
    )?;
    let rows = expand(
        &root,
        &pair("res://a/one.png", "res://b/one.png"),
        &AtomicBool::new(false),
    )?;
    let names: Vec<(&str, &str)> = rows
        .iter()
        .map(|row| (row.from.as_str(), row.to.as_str()))
        .collect();
    assert_eq!(
        names,
        [
            ("a/one.png", "b/one.png"),
            ("a/one.png.import", "b/one.png.import"),
            ("a/one.png.uid", "b/one.png.uid"),
        ]
    );
    for row in &rows {
        assert_eq!(ready(&root, row), Ok(()));
    }
    Ok(())
}

#[test]
fn nothing_moves_from_or_into_what_others_installed() -> Made<()> {
    let root = project(
        "builder-unit-moves-theirs",
        &[
            ("addons/kit/one.png", "theirs"),
            ("Frameworks/two.png", "theirs"),
            ("mine/three.png", "mine"),
            ("mine/addons/four.png", "mine"),
        ],
    )?;
    let cancel = AtomicBool::new(false);
    for (from, to) in [
        ("res://addons/kit/one.png", "res://mine/one.png"),
        ("res://Frameworks/two.png", "res://mine/two.png"),
        ("res://mine/three.png", "res://addons/kit/three.png"),
        ("res://mine/three.png", "res://FRAMEWORKS/three.png"),
    ] {
        let refused = expand(&root, &pair(from, to), &cancel);
        assert!(
            refused.is_err_and(|why| why.contains("addons/")),
            "{from} {to}"
        );
    }
    // Only the folders at the root are theirs.
    let own = pair("res://mine/addons/four.png", "res://mine/four.png");
    assert_eq!(expand(&root, &own, &cancel)?.len(), 1);
    Ok(())
}

#[test]
fn what_is_in_the_way_stops_the_plan_whole() -> Made<()> {
    let root = project(
        "builder-unit-moves-refused",
        &[
            ("a/one.png", "pixels"),
            ("b/one.png", "someone else's"),
            ("b/two.png.import", "orphan"),
            ("a/two.png", "pixels"),
        ],
    )?;
    let cancel = AtomicBool::new(false);
    let taken = expand(&root, &pair("res://a/one.png", "res://b/one.png"), &cancel);
    assert!(taken.is_err_and(|why| why.contains("already")));
    let orphan = expand(&root, &pair("res://a/two.png", "res://b/two.png"), &cancel);
    assert!(orphan.is_err_and(|why| why.contains("already")));
    let sidecar = expand(
        &root,
        &pair("res://a/one.png.import", "res://b/x.import"),
        &cancel,
    );
    assert!(sidecar.is_err_and(|why| why.contains("primary")));
    let climbing = expand(&root, &pair("res://a/one.png", "res://../x.png"), &cancel);
    assert!(climbing.is_err());
    let hidden = expand(
        &root,
        &pair("res://a/one.png", "res://.godot/x.png"),
        &cancel,
    );
    assert!(hidden.is_err());
    let case = expand(&root, &pair("res://a/one.png", "res://a/ONE.png"), &cancel);
    assert!(case.is_err());
    Ok(())
}

#[test]
fn a_file_another_names_stays_where_it_is() -> Made<()> {
    let root = project(
        "builder-unit-moves-named",
        &[
            ("a/one.png", "pixels"),
            (
                "c/scene.tscn",
                "[gd_scene format=3]\n[ext_resource type=\"Texture2D\" path=\"res://a/one.png\" id=\"1\"]\n",
            ),
            ("b/keep.txt", ""),
        ],
    )?;
    let cancel = AtomicBool::new(false);
    let named = expand(&root, &pair("res://a/one.png", "res://b/one.png"), &cancel);
    assert!(named.is_err_and(|why| why.contains("res://c/scene.tscn refers to")));
    Ok(())
}

#[test]
fn a_relative_reference_must_mean_the_same_after_the_move() -> Made<()> {
    let root = project(
        "builder-unit-moves-relative",
        &[
            (
                "a/scene.tscn",
                "[gd_scene format=3]\n[ext_resource type=\"Texture2D\" path=\"one.png\" id=\"1\"]\n",
            ),
            ("a/one.png", "pixels"),
            ("b/keep.txt", ""),
        ],
    )?;
    let cancel = AtomicBool::new(false);
    let moved = expand(
        &root,
        &pair("res://a/scene.tscn", "res://b/scene.tscn"),
        &cancel,
    );
    assert!(moved.is_err_and(|why| why.contains("relative reference")));
    Ok(())
}

#[test]
fn a_row_is_refused_when_the_file_changed_after_it_was_seen() -> Made<()> {
    let root = project(
        "builder-unit-moves-changed",
        &[("a/one.png", "pixels"), ("b/keep.txt", "")],
    )?;
    let rows = expand(
        &root,
        &pair("res://a/one.png", "res://b/one.png"),
        &AtomicBool::new(false),
    )?;
    let row = rows.first().ok_or("no row")?;
    fs::write(root.join("a/one.png"), "other pixels")?;
    assert!(ready(&root, row).is_err_and(|why| why.contains("changed since")));
    fs::write(root.join("a/one.png"), "pixels")?;
    fs::write(root.join("b/one.png"), "arrived late")?;
    assert!(ready(&root, row).is_err_and(|why| why.contains("occupied")));
    Ok(())
}

fn moved(root: &Path, from: &str, to: &str) -> Result<Vec<Row>, String> {
    expand(root, &pair(from, to), &AtomicBool::new(false))
}

#[test]
fn text_that_names_a_file_only_by_its_unique_id_does_not_stop_it() -> Made<()> {
    let root = project(
        "builder-unit-moves-ids",
        &[
            ("a/one.png", "pixels"),
            ("a/one.png.import", "[remap]\n\nuid=\"uid://t1\"\n"),
            (
                "a/thing.tres",
                "[gd_resource type=\"Resource\" format=3 uid=\"uid://own1\"]\n\n[resource]\n",
            ),
            ("c/names.json", "{\"a\":\"uid://t1\",\"b\":\"uid://own1\"}"),
            ("b/keep.txt", ""),
        ],
    )?;
    for (from, to) in [
        ("res://a/one.png", "res://b/one.png"),
        ("res://a/thing.tres", "res://b/thing.tres"),
    ] {
        // The id moves with the file, so what names it still finds it.
        let held = moved(&root, from, to);
        assert!(held.is_ok(), "{held:?}");
    }
    // Two identifiers that disagree are not settled by picking one.
    fs::write(root.join("a/one.png.uid"), "uid://other\n")?;
    let held = moved(&root, "res://a/one.png", "res://b/one.png");
    assert!(held.is_err_and(|why| why.contains("two different")));
    Ok(())
}

#[test]
fn every_uri_of_a_model_is_read() -> Made<()> {
    let root = project(
        "builder-unit-moves-gltf",
        &[
            ("a/one two.png", "pixels"),
            (
                "c/model.gltf",
                "{\"buffers\":[{\"uri\":\"other.bin\"}],\"images\":[{\"uri\":\"..\\/a\\/one%20two.png\"}]}",
            ),
            ("b/keep.txt", ""),
        ],
    )?;
    let held = moved(&root, "res://a/one two.png", "res://b/one two.png");
    assert!(held.is_err_and(|why| why.contains("res://c/model.gltf refers to")));
    Ok(())
}

#[test]
fn a_material_name_keeps_its_spaces_and_drops_its_options() -> Made<()> {
    let root = project(
        "builder-unit-moves-mtl",
        &[
            ("a/my texture.png", "pixels"),
            (
                "a/box.mtl",
                "newmtl box\nmap_Kd -s 1 1 1 -clamp on my texture.png\n",
            ),
            ("b/keep.txt", ""),
        ],
    )?;
    let held = moved(&root, "res://a/my texture.png", "res://b/my texture.png");
    assert!(held.is_err_and(|why| why.contains("res://a/box.mtl refers to")));
    Ok(())
}

#[test]
fn a_model_the_engine_answered_for_stops_only_what_it_names() -> Made<()> {
    let root = project(
        "builder-unit-moves-answered",
        &[
            ("a/one.png", "pixels"),
            ("a/one.png.import", "[remap]\n"),
            ("a/two.png", "pixels"),
            ("a/two.png.import", "[remap]\n"),
            ("a/data.bin", "numbers"),
            ("a/model.glb", "glTF packed"),
            ("b/keep.txt", ""),
        ],
    )?;
    let known = Known::from([(
        String::from("a/model.glb"),
        vec![String::from("uid://c1::::res://a/one.png")],
    )]);
    let asked = |from: &str, to: &str| {
        let (cancel, mut files) = (AtomicBool::new(false), Vec::new());
        expand_known(&root, &pair(from, to), &known, &mut files, &cancel)
    };
    let named = asked("res://a/one.png", "res://b/one.png");
    assert!(named.is_err_and(|why| why.contains("res://a/model.glb refers to res://a/one.png")));
    let free = asked("res://a/two.png", "res://b/two.png");
    assert!(free.is_ok(), "{free:?}");
    // What the engine never lists as a dependency stays undetermined.
    let raw = asked("res://a/data.bin", "res://b/data.bin");
    assert!(raw.is_err_and(|why| why.contains("res://a/model.glb is binary")));
    Ok(())
}

#[test]
fn what_cannot_be_looked_into_stops_the_move() -> Made<()> {
    for (name, file, bytes) in [
        ("res", "c/held.res", "RSCC packed"),
        ("scn", "c/held.scn", "RSRC plain"),
        ("glb", "a/model.glb", "glTF packed"),
    ] {
        let root = project(
            &["builder-unit-moves-", name].concat(),
            &[("a/one.png", "pixels"), (file, bytes), ("b/keep.txt", "")],
        )?;
        let held = moved(&root, "res://a/one.png", "res://b/one.png");
        assert!(held.is_err_and(|why| why.contains("cannot be checked")));
    }
    Ok(())
}

#[test]
fn a_file_with_a_second_name_is_not_moved() -> Made<()> {
    let root = project(
        "builder-unit-moves-linked",
        &[("a/one.png", "pixels"), ("b/keep.txt", "")],
    )?;
    std::fs::hard_link(root.join("a/one.png"), root.join("b/twin.png"))?;
    let held = moved(&root, "res://a/one.png", "res://b/one.png");
    assert!(held.is_err(), "one name of two was moved");
    std::fs::remove_file(root.join("b/twin.png"))?;
    moved(&root, "res://a/one.png", "res://b/one.png")?;
    Ok(())
}

#[test]
fn code_and_the_files_of_the_engine_are_not_moved() -> Made<()> {
    let root = project(
        "builder-unit-moves-kinds",
        &[
            ("project.godot", "config_version=5\n"),
            ("a/one.png", "pixels"),
            ("a/lib.dll", "code"),
            ("a/Game.RS", "code"),
            ("a/tool.GdExtension", "code"),
            ("a/notes", "text"),
            ("b/keep.txt", ""),
        ],
    )?;
    for (from, to) in [
        ("res://project.godot", "res://b/project.godot"),
        ("res://a/lib.dll", "res://b/lib.dll"),
        ("res://a/Game.RS", "res://b/Game.RS"),
        ("res://a/tool.GdExtension", "res://b/tool.GdExtension"),
        ("res://a/notes", "res://b/notes"),
        ("res://a/one.png", "res://b/one.GD"),
        ("res://a/one.png", "res://b/one.jpg"),
    ] {
        assert!(moved(&root, from, to).is_err(), "{from} → {to}");
    }
    moved(&root, "res://a/one.png", "res://b/one.PNG")?;
    Ok(())
}

#[test]
fn a_binary_material_is_looked_at_like_any_resource() -> Made<()> {
    let root = project(
        "builder-unit-moves-material",
        &[
            ("a/one.png", "pixels"),
            ("b/keep.txt", ""),
            ("c/look.material", "RSRC res://a/one.png"),
        ],
    )?;
    let refused = moved(&root, "res://a/one.png", "res://b/one.png");
    let why = refused.err().ok_or("it was moved")?;
    assert!(why.contains("res://c/look.material"), "{why}");
    Ok(())
}

#[test]
fn a_scene_as_large_as_one_that_is_read_is_moved() -> Made<()> {
    let scene = [
        "[gd_scene format=3]\n\n[sub_resource type=\"Image\" id=\"1\"]\ndata = \"",
        &"A".repeat(65 << 20),
        "\"\n\n[node name=\"Large\" type=\"Node2D\"]\n",
    ]
    .concat();
    let root = project(
        "builder-unit-moves-large",
        &[("a/large.tscn", &scene), ("b/keep.txt", "")],
    )?;
    let moving = pair("res://a/large.tscn", "res://b/large.tscn");
    let rows = expand(&root, &moving, &AtomicBool::new(false))?;
    assert_eq!(rows.len(), 1);
    for row in &rows {
        assert_eq!(ready(&root, row), Ok(()));
    }
    fs::remove_dir_all(&root)?;
    Ok(())
}

#[test]
fn a_tool_never_moves_a_manifest_or_a_document() -> Made<()> {
    const DOCUMENT: &str = include_str!("../../../../../examples/action_sample/smith.fwdoc");
    let root = project(
        "builder-unit-moves-authored",
        &[
            ("Game.fwks", "frameworks-project 1\n"),
            ("graphs/main.fwdoc", DOCUMENT),
            ("art/one.png", "pixels"),
            ("art/one.png.import", "uid=\"uid://abc\"\n"),
            ("b/keep.txt", ""),
        ],
    )?;
    let cancel = AtomicBool::new(false);
    for (from, to) in [
        ("res://Game.fwks", "res://b/Game.fwks"),
        ("res://graphs/main.fwdoc", "res://b/main.fwdoc"),
        ("res://graphs/main.fwdoc", "res://b/main.txt"),
        ("res://art/one.png", "res://b/one.FWDOC"),
        ("res://art/one.png", "res://b/one.Fwks"),
    ] {
        let refused = expand(&root, &pair(from, to), &cancel);
        assert!(
            refused.is_err_and(|why| why.contains("managed in the editor")),
            "{from} to {to}"
        );
    }
    let held = Row {
        from: String::from("graphs/main.fwdoc"),
        to: String::from("b/main.fwdoc"),
        size: DOCUMENT.len() as u64,
        sum: sum_of(DOCUMENT.as_bytes()),
    };
    assert!(ready(&root, &held).is_err_and(|why| why.contains("managed in the editor")));
    let rows = expand(
        &root,
        &pair("res://art/one.png", "res://b/two.png"),
        &cancel,
    )?;
    assert_eq!(rows.len(), 2);
    for row in &rows {
        assert_eq!(ready(&root, row), Ok(()));
    }
    Ok(())
}
