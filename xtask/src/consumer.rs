use crate::native::{engine_check, library, target_dir, validate_output};
use crate::network;
use crate::process::{Runner, failure};
use crate::sources;
use std::env;
use std::env::consts::DLL_SUFFIX;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;

const ROOT: &str = "artifacts/local/consumer";
const SAMPLE_PASS: &str = "ok action_sample_passed";
const SAMPLE: &str = "examples/action_sample/project";
/// What the exported sample is given after `--` to look for the files of
/// authoring, and what it prints once it has found none.
const EXCLUSION_ASK: &str = "--check-exclusion";
const EXCLUSION_PASS: &str = "ok exclusion_checked";
/// The files of authoring the sample is consumed with, as its export check names them.
const MANIFEST: &str = "Sample.fwks";
const DOCUMENT: &str = "graphs/smith.fwdoc";
const REPORT: &str = "FRAMEWORKS_MIGRATION.md";
/// The export templates of the two profiles, as Godot names them.
const TEMPLATE_DEBUG: &str = "linux_debug.x86_64";
const TEMPLATE_RELEASE: &str = "linux_release.x86_64";
/// The exported program.
const GAME: &str = "consumer.x86_64";

/// The path as Godot is given it: absolute and otherwise as it is, since a
/// backslash is part of a name here.
fn godot_path(path: &Path) -> io::Result<String> {
    let path = std::path::absolute(path)?;
    path.into_os_string()
        .into_string()
        .map_err(|_| failure("Godot paths must be valid Unicode"))
}

/// Where Godot keeps the export templates of this user. `variable` reads the
/// environment.
fn installed_templates(variable: &dyn Fn(&str) -> Option<OsString>) -> Option<PathBuf> {
    let data = variable("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| variable("HOME").map(|home| PathBuf::from(home).join(".local/share")))?;
    Some(data.join("godot/export_templates/4.8.stable"))
}

fn resolve_templates(explicit: Option<PathBuf>) -> io::Result<PathBuf> {
    let path = explicit
        .or_else(|| installed_templates(&|name| env::var_os(name)))
        .ok_or_else(|| failure("install Godot 4.8 export templates or pass --templates PATH"))?;
    for file in [TEMPLATE_DEBUG, TEMPLATE_RELEASE] {
        if !path.join(file).is_file() {
            return Err(failure(["missing export template: ", file].concat()));
        }
    }
    Ok(path)
}

/// The export preset of the sample. It has no console wrapper: on Linux that
/// is a shell script beside the game.
fn preset(debug: &str, release: &str) -> String {
    [
        "[preset.0]\nname=\"Linux\"\nplatform=\"Linux\"\nrunnable=true\n",
        "export_filter=\"all_resources\"\ninclude_filter=\"\"\n",
        "exclude_filter=\"*.fwks,*.fwdoc,FRAMEWORKS_MIGRATION.md\"\n",
        "[preset.0.options]\n",
        "binary_format/architecture=\"x86_64\"\nbinary_format/embed_pck=false\n",
        "debug/export_console_wrapper=0\n",
        "custom_template/debug=\"",
        debug,
        "\"\ncustom_template/release=\"",
        release,
        "\"\n",
    ]
    .concat()
}

fn write_preset(project: &Path, templates: &Path) -> io::Result<()> {
    let debug = godot_path(&templates.join(TEMPLATE_DEBUG))?;
    let release = godot_path(&templates.join(TEMPLATE_RELEASE))?;
    fs::write(project.join("export_presets.cfg"), preset(&debug, &release))
}

/// A shared library by its name, a versioned one included.
fn is_library(path: &Path) -> bool {
    path.file_name().is_some_and(|name| {
        let name = name.to_string_lossy().to_ascii_lowercase();
        name.ends_with(DLL_SUFFIX) || name.contains(&[DLL_SUFFIX, "."].concat())
    })
}

fn libraries(folder: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            libraries(&entry.path(), found)?;
        } else if is_library(&entry.path()) {
            found.push(entry.path());
        }
    }
    Ok(())
}

/// The export holds one library, the game's own that was built for its profile:
/// no other one, and no adapter of the tools, is taken as proof.
fn holds_only(export: &Path, built: &Path) -> io::Result<()> {
    let mut found = Vec::new();
    libraries(export, &mut found)?;
    let same = match found.as_slice() {
        [held] => held.file_name() == built.file_name() && fs::read(held)? == fs::read(built)?,
        _ => false,
    };
    if same {
        return Ok(());
    }
    let listed: Vec<_> = found.iter().map(|held| held.to_string_lossy()).collect();
    Err(failure(
        [
            &export.to_string_lossy(),
            ": the export must hold only ",
            &built.to_string_lossy(),
            ", it holds: ",
            &listed.join(", "),
        ]
        .concat(),
    ))
}

fn export_project(
    runner: &mut Runner,
    engine: &Path,
    project: &Path,
    templates: &Path,
    kind: &str,
    marker: &str,
) -> io::Result<()> {
    write_preset(project, templates)?;
    let project_path = godot_path(project)?;
    engine_check(
        runner,
        engine,
        &[kind, "-consumer-import"].concat(),
        &["--headless", "--path", &project_path, "--import"],
        &[],
    )?;
    for (profile, flag) in [("debug", "--export-debug"), ("release", "--export-release")] {
        let name = [kind, "-", profile].concat();
        let output = Path::new(ROOT).join("exports").join(&name);
        fs::create_dir_all(&output)?;
        let exe = output.join(GAME);
        engine_check(
            runner,
            engine,
            &[&name, "-export"].concat(),
            &[
                "--headless",
                "--path",
                &project_path,
                flag,
                "Linux",
                &godot_path(&exe)?,
            ],
            &[],
        )?;
        let built = library(&["action_sample_", profile].concat());
        holds_only(&output, &project.join("bin").join(built))?;
        let game = std::path::absolute(&exe)?;
        let run_name = [&name, "-run"].concat();
        let log = runner.run_input(
            &run_name,
            &game,
            &["--headless", "--", EXCLUSION_ASK],
            180,
            Stdio::null(),
            Some(&output),
        )?;
        validate_output(&run_name, &log, &[marker, EXCLUSION_PASS])?;
        network::play(runner, &name, &game)?;
    }
    Ok(())
}

pub fn verify_exports(
    runner: &mut Runner,
    engine: &Path,
    templates: Option<PathBuf>,
) -> io::Result<()> {
    let templates = resolve_templates(templates)?;
    let root = Path::new(ROOT);
    if root.exists() {
        fs::remove_dir_all(root)?;
    }
    verify_sample(runner, engine, &templates)?;
    runner.note("FRAMEWORKS_EXPORT_PASS")
}

fn copy_files(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        if matches!(name.to_str(), Some(".godot" | "bin")) {
            continue;
        }
        if entry.file_type()?.is_dir() {
            copy_files(&entry.path(), &to.join(&name))?;
        } else {
            fs::copy(entry.path(), to.join(&name))?;
        }
    }
    Ok(())
}

/// Put beside the sample's game what an export must leave out. A file that is
/// not there would be left out of any export, so each is looked for.
fn add_authoring(project: &Path) -> io::Result<()> {
    fs::create_dir_all(project.join("graphs"))?;
    fs::write(
        project.join(MANIFEST),
        "frameworks-project 1\nentry graphs/smith.fwdoc\n",
    )?;
    fs::copy("examples/action_sample/smith.fwdoc", project.join(DOCUMENT))?;
    fs::write(
        project.join(REPORT),
        "Written to see that an export leaves this report out.\n",
    )?;
    for file in [MANIFEST, DOCUMENT, REPORT] {
        if !project.join(file).is_file() {
            return Err(failure(
                ["the sample lacks a file to leave out: ", file].concat(),
            ));
        }
    }
    Ok(())
}

/// A game that links GAS_Core and nothing of the editor, exported in both
/// profiles: its one library carries the adapter, and its scenario still
/// passes when it runs from the export.
fn verify_sample(runner: &mut Runner, engine: &Path, templates: &Path) -> io::Result<()> {
    let project = Path::new(ROOT).join("sample");
    copy_files(Path::new(SAMPLE), &project)?;
    add_authoring(&project)?;
    runner.cargo("sample-debug-build", &["build", "-p", "action_sample"])?;
    runner.cargo(
        "sample-release-build",
        &["build", "--release", "-p", "action_sample"],
    )?;
    fs::create_dir_all(project.join("bin"))?;
    for profile in ["debug", "release"] {
        fs::copy(
            target_dir().join(profile).join(library("action_sample")),
            project
                .join("bin")
                .join(library(&["action_sample_", profile].concat())),
        )?;
    }
    fs::create_dir_all(project.join(".godot"))?;
    fs::write(
        project.join(".godot/extension_list.cfg"),
        "res://action_sample.gdextension\n",
    )?;
    export_project(runner, engine, &project, templates, "sample", SAMPLE_PASS)?;
    // What was made from the sources: the project that was consumed and the games.
    sources::check_folder(Path::new(ROOT))
}

#[cfg(test)]
mod tests {
    use super::{godot_path, holds_only, installed_templates, preset};
    use std::ffi::{OsStr, OsString};
    use std::fs;
    use std::os::unix::ffi::OsStrExt;
    use std::path::{Path, PathBuf};

    #[test]
    fn only_the_library_that_was_built_is_proof_of_an_export() -> std::io::Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/xtask-export");
        match fs::remove_dir_all(&root) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        let out = root.join("out");
        fs::create_dir_all(&out)?;
        let built = root.join("libgame_debug.so");
        fs::write(&built, "built")?;
        fs::write(out.join("consumer.x86_64"), "game")?;
        assert!(holds_only(&out, &built).is_err(), "no library");
        fs::write(out.join("libother.so"), "built")?;
        assert!(holds_only(&out, &built).is_err(), "another name");
        fs::remove_file(out.join("libother.so"))?;
        fs::write(out.join("libgame_debug.so"), "stale")?;
        assert!(holds_only(&out, &built).is_err(), "other contents");
        fs::write(out.join("libgame_debug.so"), "built")?;
        holds_only(&out, &built)?;
        for besides in ["libframeworks_development.so", "libtools.so.1", "OLD.SO"] {
            fs::write(out.join(besides), "tools")?;
            assert!(holds_only(&out, &built).is_err(), "{besides}");
            fs::remove_file(out.join(besides))?;
        }
        fs::remove_dir_all(&root)
    }

    #[test]
    fn templates_are_looked_for_where_godot_installs_them() {
        let at = |set: &[(&str, &str)]| {
            installed_templates(&|name| {
                set.iter()
                    .find(|(held, _)| *held == name)
                    .map(|(_, value)| OsString::from(value))
            })
        };
        let under = |data: &str| {
            Some(PathBuf::from(
                [data, "/godot/export_templates/4.8.stable"].concat(),
            ))
        };
        let home = ("HOME", "/home/someone");
        assert_eq!(at(&[home]), under("/home/someone/.local/share"));
        assert_eq!(at(&[home, ("XDG_DATA_HOME", "/data")]), under("/data"));
        let relative = ("XDG_DATA_HOME", "data");
        assert_eq!(at(&[home, relative]), under("/home/someone/.local/share"));
        assert_eq!(at(&[]), None);
    }

    #[test]
    fn the_preset_exports_for_linux_and_writes_no_script() {
        let held = preset("/t/linux_debug.x86_64", "/t/linux_release.x86_64");
        for line in [
            "platform=\"Linux\"",
            "binary_format/architecture=\"x86_64\"",
            "debug/export_console_wrapper=0",
            "custom_template/debug=\"/t/linux_debug.x86_64\"",
            "custom_template/release=\"/t/linux_release.x86_64\"",
        ] {
            assert!(held.lines().any(|written| written == line), "{line}");
        }
    }

    #[test]
    fn godot_is_given_an_absolute_path_as_it_is() -> std::io::Result<()> {
        assert_eq!(godot_path(Path::new("/a/b\\c"))?, "/a/b\\c");
        assert!(Path::new(&godot_path(Path::new("relative"))?).is_absolute());
        let unreadable = OsStr::from_bytes(b"/a/\xff");
        assert!(godot_path(Path::new(unreadable)).is_err());
        Ok(())
    }
}
