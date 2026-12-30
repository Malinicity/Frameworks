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

/// Why the project at `root` is not admitted, or nothing when it is.
fn refusal(root: &Path) -> String {
    match admit(root, &AtomicBool::new(false)) {
        Ok(()) => String::new(),
        Err(why) => why,
    }
}

fn told(name: &str, files: &[(&str, &str)]) -> Made<String> {
    Ok(refusal(&project(name, files)?))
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
    holds(
        &told("binary", &[("mesh.res", "RSRC")])?,
        &["res://mesh.res", "could not be verified"],
    );
    let large = project("large", &[("big.tres", "123456789")])?.join("big.tres");
    assert_eq!(bytes(&large, 8), Err(inspect::LARGE));
    assert_eq!(bytes(&large, 9).map(|held| held.len()), Ok(9));
    Ok(())
}

#[test]
fn a_scene_that_carries_its_model_and_textures_is_inspected_whole() -> Made<()> {
    // Past the 16 MiB a real character with its textures inside already takes.
    let pixels = "A".repeat(24 << 20);
    let scene = [
        SCENE,
        "\n[sub_resource type=\"PortableCompressedTexture2D\" id=\"1\"]\n",
        "_data = PackedByteArray(\"",
        &pixels,
        "\")\n\n[node name=\"Hero\" type=\"Node3D\"]\n",
    ]
    .concat();
    assert_eq!(told("carried", &[("hero.tscn", &scene)])?, "");
    let hidden = [
        &scene,
        "script = ExtResource(\"2\")\n\n[sub_resource type=\"GDScript\" id=\"3\"]\n",
    ]
    .concat();
    let why = told("carried-script", &[("hero.tscn", &hidden)])?;
    holds(&why, &["res://hero.tscn", "a script kept inside the file"]);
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
fn what_a_project_refers_to_in_the_folder_of_the_engine_is_looked_into() -> Made<()> {
    let settings =
        "config_version=5\n\n[application]\n\nrun/main_scene=\"res://.godot/boot.tscn\"\n";
    let boot = "[gd_scene format=3]\n\n[sub_resource type=\"GDScript\" id=\"1\"]\n";
    let scene = "[gd_scene load_steps=2 format=3]\n\n[ext_resource type=\"PackedScene\" path=\"res://.Godot/imported/in.scn\" id=\"1\"]\n";
    let why = told(
        "engine-folder",
        &[
            ("project.godot", settings),
            ("main.tscn", scene),
            (".godot/boot.tscn", boot),
            (".godot/imported/in.scn", "RSRC"),
        ],
    )?;
    holds(&why, &["res://.godot/boot.tscn:3"]);
    holds(
        &why,
        &["res://.Godot/imported/in.scn", "could not be verified"],
    );
    Ok(())
}

/// A cache of identities as the engine writes it: a count, then for each entry
/// its number, the length of its path and the path.
fn identities(paths: &[&str]) -> Made<Vec<u8>> {
    let mut held = Vec::from(u32::try_from(paths.len())?.to_le_bytes());
    for (number, path) in (1_u64..).zip(paths) {
        held.extend(number.to_le_bytes());
        held.extend(u32::try_from(path.len())?.to_le_bytes());
        held.extend(path.as_bytes());
    }
    Ok(held)
}

#[test]
fn what_an_identity_leads_to_is_looked_into() -> Made<()> {
    let settings = "config_version=5\n\n[application]\n\nrun/main_scene=\"uid://b\"\n";
    let boot = "[gd_scene format=3]\n\n[sub_resource type=\"GDScript\" id=\"1\"]\n";
    let root = project(
        "identities",
        &[
            ("project.godot", settings),
            (".godot/boot.tscn", boot),
            ("kept/.gdignore", ""),
            ("kept/auto.gd", "extends Node\n"),
        ],
    )?;
    fs::write(
        root.join(".godot/uid_cache.bin"),
        identities(&[
            "res://.godot/boot.tscn",
            "res://kept/auto.gd",
            "res://gone.tscn",
        ])?,
    )?;
    let why = refusal(&root);
    holds(&why, &["res://.godot/boot.tscn:3", "res://kept/auto.gd"]);
    assert!(!why.contains("gone"), "a file that is not there: {why}");
    Ok(())
}

#[test]
fn a_cache_of_identities_that_is_not_whole_is_refused() -> Made<()> {
    let root = project(
        "identities-cut",
        &[("main.tscn", SCENE), ("godot/keep", "")],
    )?;
    let mut cut = identities(&["res://main.tscn"])?;
    cut.truncate(cut.len() - 2);
    fs::write(root.join("godot/uid_cache.bin"), cut)?;
    holds(
        &refusal(&root),
        &["res://godot/uid_cache.bin", "cannot be read"],
    );
    Ok(())
}

#[test]
fn what_the_engine_made_and_nothing_refers_to_is_not_looked_into() -> Made<()> {
    let why = told(
        "engine-cache",
        &[
            ("main.tscn", SCENE),
            (".godot/imported/model.glb-0.scn", "RSRC"),
            (".godot/exported/1/export-0-main.scn", "RSRC"),
            (".godot/editor/kept.res", "RSRC"),
        ],
    )?;
    assert_eq!(why, "");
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
