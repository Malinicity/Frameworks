use super::*;
use crate::resource_tools::Replace;

fn previewed(root: &Path, pairs: &[(String, String)]) -> Result<(Vec<Row>, Vec<Replace>), String> {
    let mut files = Vec::new();
    let cancel = AtomicBool::new(false);
    let rows = expand_known(root, pairs, &Known::new(), &mut files, &cancel)?;
    Ok((rows, files))
}

fn after(files: &[Replace], path: &str) -> Option<String> {
    let held = files.iter().find(|held| held.path == path)?;
    String::from_utf8(held.after.clone()).ok()
}

const SCENE: &str = "[gd_scene format=3]\n\n[ext_resource type=\"Texture2D\" uid=\"uid://t1\" path=\"res://a/one.png\" id=\"1\"]\n\n[node name=\"A\" type=\"Node\"]\nmetadata/other = \"res://a/one.png.bak\"\n";
const SETTINGS: &str = "config_version=5\n\n[application]\n\nconfig/icon=\"res://a/one.png\"\n\n[autoload]\n\nHud=\"*res://a/one.png\"\n";
const IMPORT: &str =
    "[remap]\n\nuid=\"uid://m\"\n\n[params]\n\nroughness/src_normal=\"res://a/one.png\"\n";

#[test]
fn whole_quoted_paths_are_written_anew_where_text_names_a_moved_file() -> Made<()> {
    let root = project(
        "builder-unit-rewrite-paths",
        &[
            ("a/one.png", "pixels"),
            ("a/one.png.bak", "another file"),
            ("b/keep.txt", ""),
            ("c/scene.tscn", SCENE),
            ("c/other.png", "pixels"),
            ("c/other.png.import", IMPORT),
            ("project.godot", SETTINGS),
        ],
    )?;
    let pairs = pair("res://a/one.png", "res://b/two.png");
    let (rows, files) = previewed(&root, &pairs)?;
    assert_eq!(rows.len(), 1);
    assert_eq!(files.len(), 3);
    assert_eq!(
        after(&files, "c/scene.tscn"),
        Some(SCENE.replace("\"res://a/one.png\"", "\"res://b/two.png\""))
    );
    assert_eq!(
        after(&files, "c/other.png.import"),
        Some(IMPORT.replace("a/one.png", "b/two.png"))
    );
    assert_eq!(
        after(&files, "project.godot"),
        Some(SETTINGS.replace("a/one.png", "b/two.png"))
    );
    assert!(files.iter().all(|held| held.before != held.after));
    // A preview writes nothing.
    assert_eq!(fs::read_to_string(root.join("c/scene.tscn"))?, SCENE);

    // Applying asks again: what names the file must all be in the proposal.
    let cancel = AtomicBool::new(false);
    let written: Vec<String> = files.iter().map(|held| held.path.clone()).collect();
    assert_eq!(Row::planned(&root, &pairs, &written, &cancel)?, rows);
    assert!(expand(&root, &pairs, &cancel).is_err_and(|why| why.contains("refers to")));
    fs::write(root.join("c/later.tscn"), SCENE)?;
    let later = Row::planned(&root, &pairs, &written, &cancel);
    assert!(later.is_err_and(|why| why.contains("res://c/later.tscn refers to")));
    Ok(())
}

#[test]
fn a_tool_change_and_the_new_path_are_one_file() -> Made<()> {
    let root = project(
        "builder-unit-rewrite-set",
        &[
            ("a/one.png", "pixels"),
            ("a/one.png.bak", "another file"),
            ("b/keep.txt", ""),
            ("c/scene.tscn", SCENE),
        ],
    )?;
    let set = SCENE.replace("name=\"A\"", "name=\"Set\"");
    let mut files = vec![Replace {
        path: String::from("c/scene.tscn"),
        before: SCENE.into(),
        after: set.clone().into(),
    }];
    let cancel = AtomicBool::new(false);
    let pairs = pair("res://a/one.png", "res://b/one.png");
    expand_known(&root, &pairs, &Known::new(), &mut files, &cancel)?;
    assert_eq!(files.len(), 1);
    assert_eq!(
        after(&files, "c/scene.tscn"),
        Some(set.replace("\"res://a/one.png\"", "\"res://b/one.png\""))
    );
    assert_eq!(
        files.first().map(|held| held.before.clone()),
        Some(SCENE.into())
    );
    Ok(())
}

const RELATIVE: &str =
    "[gd_scene format=3]\n[ext_resource type=\"Texture2D\" path=\"one.png\" id=\"1\"]\n";
const SHADER: &str = "shader_type spatial;\n#include \"../a/common.gdshaderinc\"\n";

#[test]
fn relative_paths_are_computed_again() -> Made<()> {
    let root = project(
        "builder-unit-rewrite-relative",
        &[
            ("a/scene.tscn", RELATIVE),
            ("a/one.png", "pixels"),
            ("a/common.gdshaderinc", "// shared\n"),
            ("c/look.gdshader", SHADER),
            ("b/deep/keep.txt", ""),
        ],
    )?;
    // The scene moves away from what it names.
    let (_, files) = previewed(
        &root,
        &pair("res://a/scene.tscn", "res://b/deep/scene.tscn"),
    )?;
    assert_eq!(
        after(&files, "a/scene.tscn"),
        Some(RELATIVE.replace("one.png", "../../a/one.png"))
    );
    // What it names moves away from it, and from a shader that stays.
    let mut both = pair("res://a/one.png", "res://b/one.png");
    both.extend(pair(
        "res://a/common.gdshaderinc",
        "res://b/common.gdshaderinc",
    ));
    let (_, files) = previewed(&root, &both)?;
    assert_eq!(
        after(&files, "a/scene.tscn"),
        Some(RELATIVE.replace("one.png", "../b/one.png"))
    );
    assert_eq!(
        after(&files, "c/look.gdshader"),
        Some(SHADER.replace("../a/", "../b/"))
    );
    // Moved together, what they say of each other stays true.
    let mut together = pair("res://a/scene.tscn", "res://b/scene.tscn");
    together.extend(pair("res://a/one.png", "res://b/one.png"));
    let (_, files) = previewed(&root, &together)?;
    assert!(files.is_empty(), "{files:?}");
    Ok(())
}

#[test]
fn what_cannot_be_written_anew_still_stops_the_move() -> Made<()> {
    for (name, file, text) in [
        ("json", "c/names.json", "{\"a\":\"res://a/one.png\"}"),
        (
            "comment",
            "c/scene.tscn",
            "[gd_scene format=3]\n; res://a/one.png\n",
        ),
        (
            "inside",
            "c/scene.tscn",
            "[gd_scene format=3]\n[sub_resource type=\"Shader\" id=\"1\"]\ncode = \"#include \\\"res://a/one.png\\\"\"\n",
        ),
        (
            "addons",
            "addons/kit/scene.tscn",
            "[gd_scene format=3]\n[ext_resource path=\"res://a/one.png\" id=\"1\"]\n",
        ),
    ] {
        let root = project(
            &["builder-unit-rewrite-refused-", name].concat(),
            &[("a/one.png", "pixels"), (file, text), ("b/keep.txt", "")],
        )?;
        let held = previewed(&root, &pair("res://a/one.png", "res://b/one.png"));
        assert!(held.is_err(), "{name}: {held:?}");
        assert_eq!(fs::read_to_string(root.join(file))?, text);
    }
    Ok(())
}

const MODEL: &str = "[remap]\n\nuid=\"uid://m1\"\n\n[deps]\n\nsource_file=\"res://a/m.gltf\"\n\n[params]\n\n_subresources={\n\"materials\": {\n\"wood\": {\n\"use_external/path\": \"res://a/wood.tres\"\n}\n}\n}\n";

#[test]
fn the_import_record_of_a_moved_file_follows_what_it_names() -> Made<()> {
    let root = project(
        "builder-unit-rewrite-record",
        &[
            ("a/m.gltf", "{}"),
            ("a/m.gltf.import", MODEL),
            (
                "a/wood.tres",
                "[gd_resource type=\"Resource\" format=3]\n\n[resource]\n",
            ),
            ("b/keep.txt", ""),
        ],
    )?;
    let mut both = pair("res://a/m.gltf", "res://b/m.gltf");
    both.extend(pair("res://a/wood.tres", "res://b/wood.tres"));
    let (rows, files) = previewed(&root, &both)?;
    let written = MODEL
        .replace("res://a/m.gltf", "res://b/m.gltf")
        .replace("res://a/wood.tres", "res://b/wood.tres");
    assert_eq!(after(&files, "a/m.gltf.import"), Some(written));
    assert!(rows.iter().any(|row| row.from == "a/m.gltf.import"));
    Ok(())
}
