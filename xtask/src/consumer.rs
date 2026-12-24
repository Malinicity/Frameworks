use crate::native::{engine_check, prefer_console, target_dir, validate_output};
use crate::network;
use crate::process::{Runner, failure};
use crate::sources;
use std::env;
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

fn godot_path(path: &Path) -> io::Result<String> {
    let path = std::path::absolute(path)?;
    let path = path
        .to_str()
        .ok_or_else(|| failure("Godot paths must be valid Unicode"))?;
    Ok(path.replace('\\', "/"))
}

fn resolve_templates(explicit: Option<PathBuf>) -> io::Result<PathBuf> {
    let path = explicit
        .or_else(|| {
            env::var_os("APPDATA")
                .map(|path| PathBuf::from(path).join("Godot/export_templates/4.8.stable"))
        })
        .ok_or_else(|| failure("install Godot 4.8 export templates or pass --templates PATH"))?;
    for file in ["windows_debug_x86_64.exe", "windows_release_x86_64.exe"] {
        if !path.join(file).is_file() {
            return Err(failure(["missing export template: ", file].concat()));
        }
    }
    Ok(path)
}

fn write_preset(project: &Path, templates: &Path) -> io::Result<()> {
    let debug = godot_path(&templates.join("windows_debug_x86_64.exe"))?;
    let release = godot_path(&templates.join("windows_release_x86_64.exe"))?;
    let preset = [
        "[preset.0]\nname=\"Windows\"\nplatform=\"Windows Desktop\"\nrunnable=true\n",
        "export_filter=\"all_resources\"\ninclude_filter=\"\"\n",
        "exclude_filter=\"*.fwks,*.fwdoc,FRAMEWORKS_MIGRATION.md\"\n",
        "[preset.0.options]\n",
        "binary_format/architecture=\"x86_64\"\nbinary_format/embed_pck=false\n",
        "application/modify_resources=false\napplication/export_angle=2\napplication/export_d3d12=2\n",
        "debug/export_console_wrapper=2\n",
        "custom_template/debug=\"",
        &debug,
        "\"\ncustom_template/release=\"",
        &release,
        "\"\n",
    ]
    .concat();
    fs::write(project.join("export_presets.cfg"), preset)
}

fn libraries(folder: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            libraries(&entry.path(), found)?;
        } else if entry
            .path()
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("dll"))
        {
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
        let exe = output.join("consumer.exe");
        engine_check(
            runner,
            engine,
            &[&name, "-export"].concat(),
            &[
                "--headless",
                "--path",
                &project_path,
                flag,
                "Windows",
                &godot_path(&exe)?,
            ],
            &[],
        )?;
        let built = ["action_sample_", profile, ".dll"].concat();
        holds_only(&output, &project.join("bin").join(built))?;
        let game = std::path::absolute(&exe)?;
        let program = prefer_console(game.clone());
        let run_name = [&name, "-run"].concat();
        let log = runner.run_input(
            &run_name,
            &program,
            &["--headless", "--", EXCLUSION_ASK],
            180,
            Stdio::null(),
            Some(&output),
        )?;
        validate_output(&run_name, &log, &[marker, EXCLUSION_PASS])?;
        // The game itself and not its console wrapper: ending it ends the game.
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
            target_dir().join(profile).join("action_sample.dll"),
            project
                .join("bin")
                .join(["action_sample_", profile, ".dll"].concat()),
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
    use super::holds_only;
    use std::fs;
    use std::path::Path;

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
        let built = root.join("game_debug.dll");
        fs::write(&built, "built")?;
        assert!(holds_only(&out, &built).is_err(), "no library");
        fs::write(out.join("other.dll"), "built")?;
        assert!(holds_only(&out, &built).is_err(), "another name");
        fs::remove_file(out.join("other.dll"))?;
        fs::write(out.join("game_debug.dll"), "stale")?;
        assert!(holds_only(&out, &built).is_err(), "other contents");
        fs::write(out.join("game_debug.dll"), "built")?;
        holds_only(&out, &built)?;
        fs::write(out.join("frameworks_development.dll"), "tools")?;
        assert!(holds_only(&out, &built).is_err(), "a library besides");
        Ok(())
    }
}
