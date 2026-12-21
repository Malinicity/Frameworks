use crate::native::{engine_check, prefer_console, target_dir, validate_output};
use crate::process::{Runner, failure};
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;

const ROOT: &str = "artifacts/local/consumer";
const SAMPLE_PASS: &str = "ok action_sample_passed";
const SAMPLE: &str = "examples/action_sample/project";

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
        "export_filter=\"all_resources\"\ninclude_filter=\"\"\nexclude_filter=\"\"\n",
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

fn contains_library(path: &Path) -> io::Result<bool> {
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            if contains_library(&entry.path())? {
                return Ok(true);
            }
        } else if entry.path().extension().is_some_and(|ext| ext == "dll") {
            return Ok(true);
        }
    }
    Ok(false)
}

fn export_project(
    runner: &mut Runner,
    engine: &Path,
    project: &Path,
    templates: &Path,
    kind: &str,
    marker: &str,
    native: bool,
) -> io::Result<()> {
    write_preset(project, templates)?;
    let project_path = godot_path(project)?;
    engine_check(
        runner,
        engine,
        &[kind, "-consumer-import"].concat(),
        &[
            "--headless",
            "--path",
            &project_path,
            "--editor",
            "--import",
        ],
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
        if contains_library(&output)? != native {
            return Err(failure(
                [&name, ": unexpected native library content"].concat(),
            ));
        }
        let program = prefer_console(std::path::absolute(exe)?);
        let run_name = [&name, "-run"].concat();
        let log = runner.run_input(
            &run_name,
            &program,
            &["--headless"],
            180,
            Stdio::null(),
            Some(&output),
        )?;
        validate_output(&run_name, &log, &[marker])?;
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

/// A game that links GAS_Core and nothing of the editor, exported in both
/// profiles: its one library carries the adapter, and its scenario still
/// passes when it runs from the export.
fn verify_sample(runner: &mut Runner, engine: &Path, templates: &Path) -> io::Result<()> {
    let project = Path::new(ROOT).join("sample");
    copy_files(Path::new(SAMPLE), &project)?;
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
    export_project(
        runner,
        engine,
        &project,
        templates,
        "sample",
        SAMPLE_PASS,
        true,
    )
}
