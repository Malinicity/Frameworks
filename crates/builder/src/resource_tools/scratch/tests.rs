use super::*;
use std::io;
use std::path::PathBuf;

type Made<T> = Result<T, Box<dyn std::error::Error>>;

pub(in super::super) fn folders(name: &str, files: &[(&str, &str)]) -> Made<(PathBuf, PathBuf)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target")
        .join(name);
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
    }
    let (project, copy) = (root.join("project"), root.join("copy"));
    fs::create_dir_all(&copy)?;
    for (file, text) in files {
        let path = project.join(file);
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::write(path, text)?;
    }
    Ok((project, copy))
}

#[test]
fn a_path_written_from_the_folder_of_a_scene_is_copied() -> Made<()> {
    let (project, copy) = folders(
        "builder-unit-scratch-relative",
        &[
            (
                "a/top.tscn",
                "[gd_scene format=3]\n[ext_resource type=\"Resource\" path=\"../b/held.tres\" id=\"1\"]\n",
            ),
            ("b/held.tres", "[gd_resource format=3]\n[resource]\n"),
        ],
    )?;
    scene(&project, &copy, "res://a/top.tscn")?;
    assert!(copy.join("b/held.tres").is_file());
    Ok(())
}

#[test]
fn what_a_scene_names_is_copied_whatever_the_case_of_its_ending() -> Made<()> {
    let (project, copy) = folders(
        "builder-unit-scratch-case",
        &[
            (
                "Main.TSCN",
                "[gd_scene format=3]\n[ext_resource type=\"Resource\" path=\"res://Held.Tres\" id=\"1\"]\n",
            ),
            (
                "Held.Tres",
                "[gd_resource format=3]\n[ext_resource path=\"res://deep.png\" id=\"1\"]\n[resource]\n",
            ),
            ("deep.png", "pixels"),
        ],
    )?;
    scene(&project, &copy, "res://Main.TSCN")?;
    assert!(copy.join("deep.png").is_file());
    Ok(())
}

#[test]
fn a_quote_written_inside_a_text_does_not_hide_what_was_made() -> Made<()> {
    let record = "[remap]\nmetadata={\"label\": \"a \\\" quote\"}\n\n[deps]\ndest_files=[\"res://.godot/imported/a.ctex\"]\n";
    assert_eq!(imported(record)?, [".godot/imported/a.ctex"]);
    Ok(())
}

#[test]
fn a_record_that_leads_out_of_the_project_copies_nothing() -> Made<()> {
    let record = "[remap]\npath=\"res://.godot/../../outside.txt\"\n";
    let scene_text = "[gd_scene format=3]\n[ext_resource path=\"res://one.png\" id=\"1\"]\n";
    // Two folders below the copy's, so that the same steps up lead elsewhere from the copy.
    let (held, copy) = folders(
        "builder-unit-scratch-escape",
        &[
            ("held/project/top.tscn", scene_text),
            ("held/project/one.png", "pixels"),
            ("held/project/one.png.import", record),
            ("held/outside.txt", "not of the project"),
        ],
    )?;
    let outside = copy.with_file_name("outside.txt");
    let answer = scene(&held.join("held/project"), &copy, "res://top.tscn");
    assert!(!outside.exists(), "a file was written outside the copy");
    assert!(matches!(answer, Err(StoreError::Rejected(_))));
    Ok(())
}

#[test]
fn a_file_behind_a_junction_is_not_copied() -> Made<()> {
    let scene_text =
        "[gd_scene format=3]\n[ext_resource path=\"res://linked/held.tres\" id=\"1\"]\n";
    let (project, copy) = folders("builder-unit-scratch-junction", &[("top.tscn", scene_text)])?;
    let outside = project.with_file_name("outside");
    fs::create_dir_all(&outside)?;
    fs::write(
        outside.join("held.tres"),
        "[gd_resource format=3]\n[resource]\n",
    )?;
    let windows = |path: &Path| path.to_string_lossy().replace('/', "\\");
    let made = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(windows(&project.join("linked")))
        .arg(windows(&outside))
        .output()?;
    assert!(made.status.success(), "the junction could not be made");
    let answer = scene(&project, &copy, "res://top.tscn");
    assert!(!copy.join("linked").exists(), "a file went through");
    assert!(matches!(answer, Err(StoreError::Rejected(_))));
    Ok(())
}

#[test]
fn two_files_made_into_one_are_copied_once() -> Made<()> {
    let record = "[remap]\npath=\"res://.godot/imported/shared.ctex\"\n";
    let (project, copy) = folders(
        "builder-unit-scratch-shared",
        &[
            (
                "top.tscn",
                "[gd_scene format=3]\n[ext_resource path=\"res://one.png\" id=\"1\"]\n[ext_resource path=\"res://two.png\" id=\"2\"]\n",
            ),
            ("one.png", "pixels"),
            ("two.png", "pixels"),
            ("one.png.import", record),
            ("two.png.import", record),
            (".godot/imported/shared.ctex", "made"),
        ],
    )?;
    scene(&project, &copy, "res://top.tscn")?;
    Ok(())
}

#[test]
fn a_bus_layout_named_by_identity_is_laid_where_the_engine_looks() -> Made<()> {
    let layout =
        "[gd_resource type=\"AudioBusLayout\" format=3 uid=\"uid://bbuses\"]\n[resource]\n";
    let (project, copy) = folders(
        "builder-unit-scratch-buses",
        &[
            (
                "project.godot",
                "[audio]\n\nbuses/default_bus_layout=\"uid://bbuses\"\n",
            ),
            ("sound/buses.tres", layout),
            ("top.tscn", "[gd_scene format=3]\n"),
        ],
    )?;
    scene(&project, &copy, "res://top.tscn")?;
    assert_eq!(
        fs::read_to_string(copy.join("default_bus_layout.tres"))?,
        layout
    );
    Ok(())
}

/// The engine's imported scene names the pictures of a model, and it is not text: they are told
/// by what the engine recorded and by the model itself.
#[test]
fn the_pictures_of_a_model_are_copied_with_it() -> Made<()> {
    let json = r#"{"images":[{"uri":"maps/wood%20grain.png"},{"name":"Paint","mimeType":"image/png","bufferView":0}]}"#;
    let record =
        "[remap]\nimporter=\"scene\"\n\n[deps]\ndest_files=[\"res://.godot/imported/m.scn\"]\n";
    let (project, copy) = folders(
        "builder-unit-scratch-model",
        &[
            (
                "main.tscn",
                "[gd_scene format=3]\n[ext_resource type=\"PackedScene\" path=\"res://a/hero.gltf\" id=\"1\"]\n",
            ),
            ("a/hero.gltf", json),
            ("a/hero.gltf.import", record),
            (".godot/imported/m.scn", "binary"),
            ("a/hero_Paint.png", "pixels"),
            ("a/hero_Paint.png.import", "[remap]\n"),
            ("a/maps/wood grain.png", "pixels"),
            ("a/heron.png", "another's"),
            ("a/hero_sword_Steel.png", "another model's"),
            (
                ".godot/editor/filesystem_cache10",
                "::res://a/::1\nhero.gltf::PackedScene::1::1::1::1::::<><><>0<>0<>x<>res://.godot/imported/m.scn::uid://b::::res://a/hero_Paint.png\nhero_sword.glb::PackedScene::2::1::1::1::::<><><>0<>0<>x<>res://.godot/imported/s.scn::uid://c::::res://a/hero_sword_Steel.png\n",
            ),
        ],
    )?;
    scene(&project, &copy, "res://main.tscn")?;
    assert!(!copy.join("a/hero_sword_Steel.png").exists());
    assert!(copy.join("a/hero_Paint.png").is_file());
    assert!(copy.join("a/hero_Paint.png.import").is_file());
    assert!(copy.join("a/maps/wood grain.png").is_file());
    assert!(!copy.join("a/heron.png").exists());
    Ok(())
}
