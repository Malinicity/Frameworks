use crate::native::{engine_check, prefer_console, target_dir, validate_output};
use crate::process::{Runner, failure};
use std::env;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use visual::{IntegerLiteral, emit_integer};

const ROOT: &str = "artifacts/local/consumer";
const VISUAL_PASS: &str = "FRAMEWORKS_VISUAL_CONSUMER_PASS";
const NATIVE_PASS: &str = "FRAMEWORKS_NATIVE_CONSUMER_PASS";
const SAMPLE_PASS: &str = "ok action_sample_passed";
const SAMPLE: &str = "examples/action_sample/project";
const PROJECT: &str = include_str!("../fixtures/consumer/project.godot");
const SCENE: &str = include_str!("../fixtures/consumer/main.tscn");
const VISUAL: &str = include_str!("../fixtures/consumer/visual.gd");
const NATIVE: &str = include_str!("../fixtures/consumer/native.gd");
const EXTENSION: &str = include_str!("../fixtures/consumer/frameworks.gdextension");

fn godot_path(path: &Path) -> io::Result<String> {
    let path = std::path::absolute(path)?;
    let path = path
        .to_str()
        .ok_or_else(|| failure("Godot paths must be valid Unicode"))?;
    Ok(path.replace('\\', "/"))
}

fn create_project(path: &Path, script: &str) -> io::Result<()> {
    fs::create_dir_all(path)?;
    fs::write(path.join("project.godot"), PROJECT)?;
    fs::write(path.join("main.tscn"), SCENE)?;
    fs::write(path.join("main.gd"), script)
}

pub fn verify_debug(runner: &mut Runner, engine: &Path) -> io::Result<()> {
    let root = Path::new(ROOT);
    if root.exists() {
        fs::remove_dir_all(root)?;
    }
    let project = root.join("visual");
    create_project(&project, VISUAL)?;
    let generated = emit_integer(IntegerLiteral::new(42));
    fs::write(project.join("generated.gd"), generated.source())?;
    let location = [
        "res://generated.gd:",
        &generated.expression_line().to_string(),
    ]
    .concat();
    let expected_frame = ["*Frame 0 - ", &location, " in function 'value'"].concat();
    let input = root.join("continue.txt");
    fs::write(&input, "continue\n")?;
    let output = runner.run_input(
        "mapped-breakpoint",
        engine,
        &[
            "--headless",
            "--path",
            &godot_path(&project)?,
            "--debug",
            "--breakpoints",
            &location,
        ],
        60,
        Stdio::from(File::open(input)?),
        None,
    )?;
    validate_output("mapped-breakpoint", &output, &[VISUAL_PASS])?;
    if !output.contains(&expected_frame) {
        return Err(failure(
            ["missing real debugger frame: ", &expected_frame].concat(),
        ));
    }
    runner.note("FRAMEWORKS_BREAKPOINT_PASS")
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
    export_project(
        runner,
        engine,
        &root.join("visual"),
        &templates,
        "visual",
        VISUAL_PASS,
        false,
    )?;
    let native = root.join("native");
    create_project(&native, NATIVE)?;
    let addon = native.join("addons/frameworks");
    fs::create_dir_all(addon.join("bin"))?;
    fs::write(addon.join("frameworks.gdextension"), EXTENSION)?;
    fs::copy("project/tests/override.gd", native.join("override.gd"))?;
    fs::copy(
        target_dir().join("release/frameworks.dll"),
        addon.join("bin/frameworks_release.dll"),
    )?;
    // The original editor DLL remains installed in its own project.
    runner.cargo(
        "runtime-debug-build",
        &["build", "-p", "godot_adapter", "--no-default-features"],
    )?;
    fs::copy(
        target_dir().join("debug/frameworks.dll"),
        addon.join("bin/frameworks_debug.dll"),
    )?;
    fs::create_dir_all(native.join(".godot"))?;
    fs::write(
        native.join(".godot/extension_list.cfg"),
        "res://addons/frameworks/frameworks.gdextension\n",
    )?;
    export_project(
        runner,
        engine,
        &native,
        &templates,
        "native",
        NATIVE_PASS,
        true,
    )?;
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
