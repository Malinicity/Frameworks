//! What a project holds that Frameworks does not run: scripts, in files or inside scenes, and the
//! plugins of the Godot editor it enables. Frameworks starts the engine on a project only after
//! looking for these, so that nothing of the kind runs on its account. Data, shaders and native
//! extensions are not found here; the files stay where they are, for their author to correct.

mod migrate;

use crate::paths;
use crate::project::project_files;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;

pub use migrate::{Legacy, find, remove};

const SETTINGS: &str = "project.godot";
/// Files of code of the engine's own languages.
const SCRIPTS: [&str; 3] = ["gd", "gdc", "cs"];
/// Files that may hold a script inside them.
const DATA: [&str; 2] = ["tscn", "tres"];
/// The most of a scene or resource that is read to look for a script.
const LARGEST: u64 = 16 << 20;
/// The most that is told to the author at once.
const SHOWN: usize = 8;
/// What a scene says of a script it holds.
const EMBEDDED: [&str; 3] = [
    "type=\"GDScript\"",
    "type=\"CSharpScript\"",
    "script/source",
];

/// One thing found, where it is and what it is.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Leftover {
    pub path: String,
    pub why: &'static str,
}

fn named(root: &Path, path: &Path) -> String {
    let inside = match path.strip_prefix(root) {
        Ok(inside) => inside,
        Err(_) => path,
    };
    let spelled = inside.to_string_lossy().replace('\\', "/");
    ["res://", &spelled].concat()
}

/// The plugins the settings enable, as `res://` paths.
fn plugins(text: &str) -> Vec<String> {
    let Ok(read) = crate::project::Text::read(text.to_owned()) else {
        return Vec::new();
    };
    let Some(section) = read.section("editor_plugins") else {
        return Vec::new();
    };
    let Some(listed) = read.value(section, "enabled") else {
        return Vec::new();
    };
    listed
        .split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// Everything in the project at `root` that Frameworks does not run.
pub fn scan(root: &Path, cancel: &AtomicBool) -> io::Result<Vec<Leftover>> {
    let mut found = Vec::new();
    for path in project_files(root, &SCRIPTS, cancel)? {
        found.push(Leftover {
            path: named(root, &path),
            why: "a script, which Frameworks does not run",
        });
    }
    let settings = root.join(SETTINGS);
    if let Some(bytes) = paths::read(&settings, LARGEST)? {
        for plugin in plugins(&String::from_utf8_lossy(&bytes)) {
            found.push(Leftover {
                path: plugin,
                why: "an enabled plugin of the Godot editor",
            });
        }
    }
    for path in project_files(root, &DATA, cancel)? {
        let small = fs::metadata(&path).is_ok_and(|meta| meta.len() <= LARGEST);
        if !small {
            continue;
        }
        let Ok(text) = fs::read_to_string(&path) else {
            continue;
        };
        if EMBEDDED.iter().any(|mark| text.contains(mark)) {
            found.push(Leftover {
                path: named(root, &path),
                why: "a script kept inside the file",
            });
        }
    }
    Ok(found)
}

/// Why the engine is not started on the project at `root`, or nothing when it may be.
pub fn admit(root: &Path, cancel: &AtomicBool) -> Result<(), String> {
    let found = scan(root, cancel).map_err(|error| error.to_string())?;
    if found.is_empty() {
        return Ok(());
    }
    let mut said = String::from(
        "The project holds code that Frameworks does not run. Open the data it affects and correct it: ",
    );
    for finding in found.iter().take(SHOWN) {
        said.push_str(&["\n  ", &finding.path, ": ", finding.why].concat());
    }
    if found.len() > SHOWN {
        said.push_str(&["\n  and ", &(found.len() - SHOWN).to_string(), " more"].concat());
    }
    Err(said)
}

#[cfg(test)]
mod tests {
    use super::*;

    type Made<T> = Result<T, Box<dyn std::error::Error>>;

    fn project(name: &str, files: &[(&str, &str)]) -> Made<std::path::PathBuf> {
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

    #[test]
    fn a_project_of_data_and_native_extensions_is_admitted() -> Made<()> {
        let root = project(
            "builder-unit-legacy-clean",
            &[
                ("project.godot", "config_version=5\n"),
                (
                    "main.tscn",
                    "[gd_scene format=3]\n[node name=\"A\" type=\"Node\"]\n",
                ),
                ("a/shade.gdshader", "shader_type spatial;\n"),
                ("a/x.gdextension", "[configuration]\n"),
            ],
        )?;
        assert_eq!(admit(&root, &AtomicBool::new(false)), Ok(()));
        Ok(())
    }

    #[test]
    fn scripts_inside_scenes_and_enabled_plugins_are_told_with_their_place() -> Made<()> {
        let plugin = "config_version=5\n\n[editor_plugins]\n\nenabled=PackedStringArray(\"res://addons/other/plugin.cfg\")\n";
        let root = project(
            "builder-unit-legacy-found",
            &[
                ("project.godot", plugin),
                ("x/a.gd", ""),
                ("b.tscn", "[sub_resource type=\"GDScript\" id=\"1\"]\n"),
            ],
        )?;
        let found = scan(&root, &AtomicBool::new(false))?;
        let paths: Vec<&str> = found.iter().map(|held| held.path.as_str()).collect();
        assert!(paths.contains(&"res://x/a.gd"));
        assert!(paths.contains(&"res://addons/other/plugin.cfg"));
        assert!(paths.contains(&"res://b.tscn"));
        Ok(())
    }
}
