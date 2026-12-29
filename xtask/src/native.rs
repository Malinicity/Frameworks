use crate::process::{Runner, failure};
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const DLL: &str = "project/addons/frameworks/bin/frameworks.dll";

pub fn prefer_console(path: PathBuf) -> PathBuf {
    if let (Some(parent), Some(stem)) = (path.parent(), path.file_stem()) {
        for suffix in [".console.exe", "_console.exe"] {
            let candidate = parent.join([stem.to_string_lossy().as_ref(), suffix].concat());
            if candidate.is_file() {
                return candidate;
            }
        }
    }
    path
}

fn resolve_godot(explicit: Option<PathBuf>) -> io::Result<PathBuf> {
    // Keep direct Cargo/IDE and xtask builds on the same configured executable.
    // Preserve the absolute binding path verbatim to avoid changing Cargo's
    // environment fingerprint between IDE and xtask invocations.
    let configured = explicit
        .map(|path| (path, false))
        .or_else(|| env::var_os("GDRUST_GODOT_BIN").map(|path| (PathBuf::from(path), true)))
        .or_else(|| env::var_os("GODOT_EXE").map(|path| (PathBuf::from(path), false)));
    if let Some((path, binding_path)) = configured {
        if binding_path && !path.is_absolute() {
            return Err(failure(
                "GDRUST_GODOT_BIN must be an absolute executable path",
            ));
        }
        if path.is_file() {
            return if binding_path {
                Ok(path)
            } else {
                Ok(prefer_console(path.canonicalize()?))
            };
        }
        return Err(failure(
            ["Godot executable not found: ", &path.to_string_lossy()].concat(),
        ));
    }
    let mut candidates = Vec::new();
    if let Some(program_files) = env::var_os("ProgramFiles(x86)") {
        let steam = PathBuf::from(program_files).join("Steam/steamapps/common/Godot Engine");
        candidates.push(steam.join("godot.windows.opt.tools.64.console.exe"));
        candidates.push(steam.join("godot.windows.opt.tools.64.exe"));
    }
    if let Some(path) = env::var_os("PATH") {
        for directory in env::split_paths(&path) {
            candidates.push(directory.join("godot.exe"));
            candidates.push(directory.join("godot4.exe"));
        }
    }
    for candidate in candidates {
        if candidate.is_file() {
            return Ok(prefer_console(candidate.canonicalize()?));
        }
    }
    Err(failure(
        "Godot 4.8 stable not found; set GDRUST_GODOT_BIN or pass --godot PATH",
    ))
}

pub fn prepare(runner: &mut Runner, explicit: Option<PathBuf>) -> io::Result<PathBuf> {
    if !cfg!(all(windows, target_arch = "x86_64", target_env = "msvc")) {
        return Err(failure("native verification requires Windows x86_64 MSVC"));
    }
    if env::var_os("CARGO_BUILD_TARGET").is_some() {
        return Err(failure(
            "unset CARGO_BUILD_TARGET to use the native host build",
        ));
    }
    let host = runner.run("rust", Path::new("rustc"), &["-vV"], 30)?;
    if !host
        .lines()
        .any(|line| line.trim() == "host: x86_64-pc-windows-msvc")
    {
        return Err(failure("expected x86_64-pc-windows-msvc Rust host"));
    }
    let engine = resolve_godot(explicit)?;
    let version = runner.run("godot", &engine, &["--version"], 30)?;
    if !version
        .lines()
        .any(|line| line.trim().starts_with("4.8.stable."))
    {
        return Err(failure(["unexpected Godot version: ", &version].concat()));
    }
    runner.set_godot(engine.clone());
    Ok(engine)
}

pub fn target_dir() -> PathBuf {
    env::var_os("CARGO_TARGET_DIR").map_or_else(|| PathBuf::from("target"), PathBuf::from)
}

fn install(profile: &str) -> io::Result<()> {
    fs::create_dir_all("project/addons/frameworks/bin")?;
    fs::copy(target_dir().join(profile).join("frameworks.dll"), DLL)?;
    Ok(())
}

// Godot 4.7.2 exhibited a crash at shutdown when native classes were discovered
// mid-import (godot-rust/gdext#1711, godotengine/godot#111048).
// Keep deterministic startup loading on the 4.8 target.
fn register_extension() -> io::Result<()> {
    const PATH: &str = "project/.godot/extension_list.cfg";
    const EXTENSION: &str = "res://addons/frameworks/frameworks.gdextension";
    fs::create_dir_all("project/.godot")?;
    let mut list = match fs::read_to_string(PATH) {
        Ok(list) => list,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Err(error),
    };
    if !list.lines().any(|line| line.trim() == EXTENSION) {
        if !list.is_empty() && !list.ends_with('\n') {
            list.push('\n');
        }
        list.push_str(EXTENSION);
        list.push('\n');
        fs::write(PATH, list)?;
    }
    Ok(())
}

pub fn engine_check(
    runner: &mut Runner,
    engine: &Path,
    name: &str,
    args: &[&str],
    markers: &[&str],
) -> io::Result<()> {
    let output = runner.run(name, engine, args, 180)?;
    validate_output(name, &output, markers)
}

pub fn validate_output(name: &str, output: &str, markers: &[&str]) -> io::Result<()> {
    for line in output.lines() {
        let line = line.trim_start();
        if line.starts_with("ERROR:")
            || line.starts_with("SCRIPT ERROR:")
            || (line.starts_with("WARNING:")
                && (line.contains("ObjectDB") || line.contains("leaked")))
        {
            return Err(failure([name, ": ", line].concat()));
        }
    }
    for marker in markers {
        if !output.lines().any(|line| {
            let line = line.trim();
            line == *marker || line.strip_prefix("debug> ") == Some(*marker)
        }) {
            return Err(failure([name, ": missing evidence ", marker].concat()));
        }
    }
    Ok(())
}

/// The tools' node, built for the temporary projects of the tools and never for an editor.
/// Where it is built apart from every other variant of the library: the tools of the builder and
/// of the editor look for it there.
pub fn build_development(runner: &mut Runner) -> io::Result<PathBuf> {
    let target = development_target();
    runner.cargo(
        "development-build",
        &[
            "build",
            "-p",
            "godot_adapter",
            "--features",
            "development",
            "--target-dir",
            &target.to_string_lossy(),
        ],
    )?;
    Ok(target.join("debug").join("frameworks.dll"))
}

/// Where the development library is built, apart from every other variant of the library.
fn development_target() -> PathBuf {
    target_dir().join("development")
}

/// Put a built development library in the fixture project and name it in the list the engine
/// reads at startup, before anything imports.
fn place_development(built: &Path) -> io::Result<()> {
    if !built.is_file() {
        return Err(failure(
            [
                "the development library was not built: ",
                &built.to_string_lossy(),
            ]
            .concat(),
        ));
    }
    fs::create_dir_all("project/addons/frameworks/bin")?;
    fs::copy(built, DLL)?;
    register_extension()
}

/// What a scene of the runtime project names and a library made for games does not have: the
/// engine refuses to make each, and nothing else is wrong.
const ABSENT: [&str; 6] = [
    "FrameworksEditor",
    "FrameworksRun",
    "FrameworksSandbox",
    "FrameworksPreview",
    "FrameworksBridge",
    "FrameworksInput",
];

/// A library made for games has neither the editor's class nor the tools' classes: a scene
/// that names them gets the engine's refusal to make them, and nothing else is wrong. That the
/// library was loaded at all is told by the line its Rust runtime prints when it starts.
fn check_runtime(runner: &mut Runner, engine: &Path) -> io::Result<()> {
    let output = runner.run(
        "runtime",
        engine,
        &[
            "--headless",
            "--path",
            "project",
            "--quit-after",
            "2",
            "res://runtime.tscn",
        ],
        180,
    )?;
    if !output
        .lines()
        .any(|line| line.starts_with("Initialize godot-rust"))
    {
        return Err(failure("runtime: the game library was not loaded"));
    }
    let refused = |class: &str| ["Cannot get class '", class, "'"].concat();
    for class in ABSENT {
        if !output.contains(&refused(class)) {
            return Err(failure(
                ["runtime: the game library registered ", class].concat(),
            ));
        }
    }
    let others = output.lines().map(str::trim_start).any(|line| {
        line.starts_with("ERROR:") && !ABSENT.iter().any(|class| line.contains(&refused(class)))
    });
    if others {
        return Err(failure("runtime: the engine reported an error"));
    }
    runner.note("FRAMEWORKS_RUNTIME_PASS")
}

/// The development library built by `test`, the engine importing the fixture project with it
/// registered, the native check, and the library made for games.
pub fn verify(runner: &mut Runner, engine: &Path) -> io::Result<()> {
    place_development(&development_target().join("debug").join("frameworks.dll"))?;
    engine_check(
        runner,
        engine,
        "import",
        &["--headless", "--path", "project", "--import"],
        &[],
    )?;
    engine_check(
        runner,
        engine,
        "native",
        &[
            "--headless",
            "--path",
            "project",
            "res://run.tscn",
            "--",
            "native",
        ],
        &["FRAMEWORKS_NATIVE_PASS"],
    )?;
    runner.cargo(
        "runtime-build",
        &[
            "build",
            "-p",
            "godot_adapter",
            "--no-default-features",
            "--release",
        ],
    )?;
    install("release")?;
    check_runtime(runner, engine)
}
