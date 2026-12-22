//! What a project may hold and what it may not, told from the data in it. No program is written:
//! a reference to one is refused whether or not the file is there.

use super::*;

type Made<T> = Result<T, Box<dyn std::error::Error>>;

const SCENE: &str = "[gd_scene format=3]\n";

fn project(name: &str, files: &[(&str, &str)]) -> Made<std::path::PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/legacy-inspection")
        .join(name);
    match fs::remove_dir_all(&root) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.into()),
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

fn told(name: &str, files: &[(&str, &str)]) -> Made<String> {
    let root = project(name, files)?;
    match admit(&root, &AtomicBool::new(false)) {
        Ok(()) => Ok(String::new()),
        Err(why) => Ok(why),
    }
}

fn holds(why: &str, parts: &[&str]) {
    for part in parts {
        assert!(why.contains(part), "no {part} in: {why}");
    }
}

#[test]
fn a_project_of_data_shaders_and_native_extensions_is_admitted() -> Made<()> {
    let settings = "config_version=5\n\n[autoload]\n\nMusic=\"*res://music.tscn\"\n";
    let scene = "[gd_scene load_steps=2 format=3]\n\n; res://a.gd was here\n[node name=\"A\" type=\"Node\"]\nnote = \"type=\\\"GDScript\\\" script/source res://a.gd\"\n";
    let why = told(
        "clean",
        &[
            ("project.godot", settings),
            ("main.tscn", scene),
            ("music.tscn", SCENE),
            (
                "native.tres",
                "[gd_resource type=\"Resource\" format=3]\n\n[resource]\nrate = 2\n",
            ),
            ("a/shade.gdshader", "shader_type spatial;\n"),
            ("a/x.gdextension", "[configuration]\n"),
        ],
    )?;
    assert_eq!(why, "");
    Ok(())
}

#[test]
fn a_reference_to_a_program_is_told_with_its_line_though_the_file_is_not_there() -> Made<()> {
    let settings = "config_version=5\n\n[autoload]\n\nBoot=\"*res://boot.GD\"\n";
    let scene = "[gd_scene load_steps=2 format=3]\n\n[ext_resource type=\"Script\" path=\"res://gone/Enemy.Cs\" id=\"1\"]\n";
    let why = told(
        "references",
        &[("project.godot", settings), ("main.tscn", scene)],
    )?;
    holds(&why, &["res://project.godot:5", "res://boot.GD"]);
    holds(&why, &["res://main.tscn:3", "res://gone/Enemy.Cs"]);
    Ok(())
}

#[test]
fn what_cannot_be_read_is_refused_and_not_passed_over() -> Made<()> {
    let plugins = "config_version=5\n\n[editor_plugins]\n\nenabled=Something(\n";
    holds(
        &told("broken-settings", &[("project.godot", plugins)])?,
        &["res://project.godot", "cannot be read"],
    );
    let listed = "config_version=5\n\n[editor_plugins]\n\nenabled=7\n";
    holds(
        &told("broken-plugins", &[("project.godot", listed)])?,
        &["res://project.godot:5", "cannot be read"],
    );
    holds(
        &told("broken-scene", &[("main.tscn", "[gd_scene format=3\n")])?,
        &["res://main.tscn", "cannot be read"],
    );
    let large = " ".repeat((16 << 20) + 1);
    holds(
        &told("large", &[("big.tres", &large)])?,
        &["res://big.tres", "too large"],
    );
    holds(
        &told("binary", &[("mesh.res", "RSRC")])?,
        &["res://mesh.res", "could not be verified"],
    );
    Ok(())
}

#[test]
fn what_a_scene_refers_to_in_an_ignored_folder_is_looked_into() -> Made<()> {
    let scene = "[gd_scene load_steps=2 format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://hidden/in.tscn\" id=\"1\"]\n";
    let inner = "[gd_scene format=3]\n\n[sub_resource type=\"GDScript\" id=\"1\"]\n";
    let why = told(
        "ignored",
        &[
            ("main.tscn", scene),
            ("hidden/.gdignore", ""),
            ("hidden/in.tscn", inner),
        ],
    )?;
    holds(&why, &["res://hidden/in.tscn:3"]);
    Ok(())
}

#[test]
fn an_enabled_plugin_and_an_embedded_script_are_told_with_their_place() -> Made<()> {
    let plugin = "config_version=5\n\n[editor_plugins]\n\nenabled=PackedStringArray(\"res://addons/other/plugin.cfg\")\n";
    let scene =
        "[gd_scene format=3]\n\n[sub_resource type=\"Resource\" id=\"1\"]\nscript/source = \"\"\n";
    let root = project("found", &[("project.godot", plugin), ("b.tscn", scene)])?;
    let found = scan(&root, &AtomicBool::new(false))?;
    let paths: Vec<&str> = found.iter().map(|held| held.path.as_str()).collect();
    assert_eq!(paths, ["res://addons/other/plugin.cfg", "res://b.tscn"]);
    Ok(())
}
