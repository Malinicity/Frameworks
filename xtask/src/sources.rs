//! What Frameworks and its games are written in: Rust, and the declarative
//! files of the engine. A file of a scripting language, or code of one held in
//! a scene or a setting, stops the check.

use crate::process::{Runner, failure};
use std::fs;
use std::io;
use std::path::Path;

/// Extensions of scripting languages and of what is compiled from them.
const SCRIPTS: [&str; 22] = [
    "bash", "bat", "cjs", "cmd", "cs", "gd", "gdc", "gde", "js", "lua", "mjs", "pl", "ps1", "psm1",
    "py", "pyc", "pyw", "rb", "sh", "ts", "vbs", "zsh",
];
/// Files of the engine that can hold code inside them.
const HOLDING: [&str; 5] = ["cfg", "escn", "godot", "tres", "tscn"];
/// What such a file says when it holds code, or turns an editor plugin on.
const HELD: [&str; 4] = [
    "type=\"GDScript\"",
    "type=\"CSharpScript\"",
    "script/source",
    "[editor_plugins]",
];

/// The path of every file of the work tree that git does not ignore.
pub fn listed(runner: &mut Runner) -> io::Result<Vec<String>> {
    let args = [
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ];
    let listed = runner.run("sources", Path::new("git"), &args, 60)?;
    let names = listed.split('\0').filter(|name| !name.is_empty());
    Ok(names.map(str::to_owned).collect())
}

/// Every file of the work tree that git does not ignore.
pub fn check(runner: &mut Runner) -> io::Result<()> {
    let listed = listed(runner)?;
    let mut found = Vec::new();
    for name in &listed {
        let path = Path::new(name);
        // A file that was deleted and is still listed is not there.
        if !path.is_file() {
            continue;
        }
        if foreign(path)? {
            found.push(name.as_str());
        }
    }
    refuse(&found)
}

/// Every file under `folder`, ignored by git or not: what was generated, a
/// consumed project and what was exported.
pub fn check_folder(folder: &Path) -> io::Result<()> {
    let mut found = Vec::new();
    walk(folder, &mut found)?;
    let found: Vec<&str> = found.iter().map(String::as_str).collect();
    refuse(&found)
}

fn walk(folder: &Path, found: &mut Vec<String>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            walk(&path, found)?;
        } else if foreign(&path)? {
            found.push(path.to_string_lossy().into_owned());
        }
    }
    Ok(())
}

fn foreign(path: &Path) -> io::Result<bool> {
    Ok(is_script(path) || (holds(path) && carries(&String::from_utf8_lossy(&fs::read(path)?))))
}

fn refuse(found: &[&str]) -> io::Result<()> {
    if found.is_empty() {
        return Ok(());
    }
    Err(failure(
        [
            "only Rust is written here, and these are not: ",
            &found.join(", "),
        ]
        .concat(),
    ))
}

fn extension(path: &Path) -> String {
    let held = path.extension().map(|held| held.to_string_lossy());
    held.map_or_else(String::new, |held| held.to_ascii_lowercase())
}

/// By the whole extension, so that `.gdextension` and `.gdignore` are not
/// taken for scripts.
fn is_script(path: &Path) -> bool {
    let name = path.file_name().map(|held| held.to_string_lossy());
    let name = name.map_or_else(String::new, |held| held.to_ascii_lowercase());
    // What the engine keeps beside a script, and what turns a plugin on.
    let beside = name.ends_with(".gd.uid") || name.ends_with(".cs.uid") || name == "plugin.cfg";
    beside || SCRIPTS.contains(&extension(path).as_str())
}

fn holds(path: &Path) -> bool {
    HOLDING.contains(&extension(path).as_str())
}

fn carries(text: &str) -> bool {
    HELD.iter().any(|held| text.contains(held))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_is_known_by_its_whole_name() {
        for name in [
            "a/player.gd",
            "a/PLAYER.GD",
            "a/player.gd.uid",
            "tool.py",
            "run.ps1",
            "Main.cs",
            "addons/x/plugin.cfg",
        ] {
            assert!(is_script(Path::new(name)), "{name}");
        }
        for name in [
            "a/game.gdextension",
            "a/game.gdextension.uid",
            "a/.gdignore",
            "a/notes.gd.md",
            "a/main.rs",
            "export_presets.cfg",
        ] {
            assert!(!is_script(Path::new(name)), "{name}");
        }
    }

    #[test]
    fn a_scene_that_holds_code_or_turns_a_plugin_on_is_found() {
        for text in [
            "[sub_resource type=\"GDScript\" id=\"1\"]",
            "script/source = \"\"",
            "[editor_plugins]",
        ] {
            assert!(holds(Path::new("main.tscn")) && carries(text), "{text}");
        }
        assert!(!carries("[node name=\"Run\" type=\"FrameworksRun\"]"));
        assert!(!holds(Path::new("main.rs")));
    }
}
