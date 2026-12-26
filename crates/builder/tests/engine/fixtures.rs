//! The native consumers of the tests: one library of nodes that a scene names, built once per
//! test session and laid in a project beside the generated library.

/// What the helpers of the consumers give back, whatever the test that asks.
pub type Made<T> = Result<T, Box<dyn std::error::Error>>;
pub type Outcome = Made<()>;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

const DESCRIPTOR: &str = "[configuration]\nentry_symbol = \"gdext_rust_init\"\ncompatibility_minimum = \"4.8\"\nreloadable = false\n\n[libraries]\nlinux.debug.x86_64 = \"res://fixtures/libframeworks_fixtures.so\"\nlinux.release.x86_64 = \"res://fixtures/libframeworks_fixtures.so\"\n";
const LISTED: &str = "res://fixtures/frameworks_fixtures.gdextension";

/// The library of the consumers, built the first time it is asked for.
pub fn library() -> Made<PathBuf> {
    static HELD: OnceLock<Result<PathBuf, String>> = OnceLock::new();
    let held = HELD.get_or_init(|| built().map_err(|error| error.to_string()));
    Ok(held.clone()?)
}

fn built() -> Made<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cargo = std::env::var_os("CARGO").ok_or("CARGO is not set")?;
    let target = root.join("target/fixtures");
    let mut build = Command::new(cargo);
    build.args(["build", "--locked", "-p", "fixtures", "--target-dir"]);
    let status = build.arg(&target).current_dir(&root).status()?;
    if !status.success() {
        return Err("the test consumers did not build".into());
    }
    let library = target.join("debug/libframeworks_fixtures.so");
    if !library.is_file() {
        return Err("the test consumers left no library".into());
    }
    Ok(library)
}

/// Put the consumers in `project` and make the engine know them before it imports.
pub fn place(project: &Path) -> Outcome {
    let folder = project.join("fixtures");
    fs::create_dir_all(&folder)?;
    fs::copy(library()?, folder.join("libframeworks_fixtures.so"))?;
    fs::write(folder.join("frameworks_fixtures.gdextension"), DESCRIPTOR)?;
    let cache = project.join(".godot");
    fs::create_dir_all(&cache)?;
    let list = cache.join("extension_list.cfg");
    let held = match fs::read_to_string(&list) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error.into()),
    };
    if !held.lines().any(|line| line == LISTED) {
        let mut text = held.trim_end().to_owned();
        if !text.is_empty() {
            text.push('\n');
        }
        text.extend([LISTED, "\n"]);
        fs::write(&list, text)?;
    }
    Ok(())
}

/// Make `project` an engine project whose main loop is the one of the consumers that runs the case
/// `name` with the one word `argument`, with the consumers laid beside what is installed there.
#[allow(
    dead_code,
    reason = "the tests that start a game by its loop use it; the others only lay the consumers"
)]
pub fn prepare(project: &Path, (name, argument): (&str, &str)) -> Outcome {
    let settings = [
        "config_version=5\n\n[application]\nconfig/name=\"generated\"\nrun/main_loop_type=\"CaseLoop\"\nrun/main_scene=\"res://run.tscn\"\n\n[frameworks]\ncase=\"",
        name,
        "\"\nargument=\"",
        argument,
        "\"\n",
    ];
    fs::write(project.join("project.godot"), settings.concat())?;
    // The engine will not start a project without a scene, however its loop is made.
    fs::write(
        project.join("run.tscn"),
        "[gd_scene format=3]\n\n[node name=\"Run\" type=\"Node\"]\n",
    )?;
    place(project)
}
