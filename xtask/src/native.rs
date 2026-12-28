use crate::process::{Runner, failure};
use std::env;
use std::env::consts::{DLL_PREFIX, DLL_SUFFIX};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

const HOST: &str = "x86_64-unknown-linux-gnu";
const ADDON_BIN: &str = "project/addons/frameworks/bin";

/// The file name this system gives the dynamic library `stem`.
pub fn library(stem: &str) -> String {
    [DLL_PREFIX, stem, DLL_SUFFIX].concat()
}

/// The library the fixture project loads.
fn addon_library() -> PathBuf {
    Path::new(ADDON_BIN).join(library("frameworks"))
}

/// Whether `path` is a file the system would start as a program.
fn runnable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|held| held.is_file() && held.permissions().mode() & 0o111 != 0)
}

/// The Godot named by `--godot`, else by the environment, else found on `PATH`.
/// `variable` reads the environment.
fn resolve_godot(
    explicit: Option<PathBuf>,
    variable: &dyn Fn(&str) -> Option<OsString>,
) -> io::Result<PathBuf> {
    // Keep direct Cargo/IDE and xtask builds on the same configured executable.
    // Preserve the absolute binding path verbatim to avoid changing Cargo's
    // environment fingerprint between IDE and xtask invocations.
    let configured = explicit
        .map(|path| (path, false))
        .or_else(|| variable("GDRUST_GODOT_BIN").map(|path| (PathBuf::from(path), true)))
        .or_else(|| variable("GODOT_EXE").map(|path| (PathBuf::from(path), false)));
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
                path.canonicalize()
            };
        }
        return Err(failure(
            ["Godot executable not found: ", &path.to_string_lossy()].concat(),
        ));
    }
    if let Some(path) = variable("PATH") {
        // `godot4` first: plain `godot` may be another major version.
        for name in ["godot4", "godot"] {
            for directory in env::split_paths(&path) {
                let candidate = directory.join(name);
                if runnable(&candidate) {
                    return candidate.canonicalize();
                }
            }
        }
    }
    Err(failure(
        "Godot 4.8 stable not found; set GDRUST_GODOT_BIN or pass --godot PATH",
    ))
}

/// Whether what `rustc -vV` says names the one host this tree is built on.
fn native_host(version: &str) -> bool {
    version
        .lines()
        .any(|line| line.trim().strip_prefix("host: ") == Some(HOST))
}

pub fn prepare(runner: &mut Runner, explicit: Option<PathBuf>) -> io::Result<PathBuf> {
    if !cfg!(all(
        target_os = "linux",
        target_arch = "x86_64",
        target_env = "gnu"
    )) {
        return Err(failure("native verification requires Linux x86_64 glibc"));
    }
    if env::var_os("CARGO_BUILD_TARGET").is_some() {
        return Err(failure(
            "unset CARGO_BUILD_TARGET to use the native host build",
        ));
    }
    let host = runner.run("rust", Path::new("rustc"), &["-vV"], 30)?;
    if !native_host(&host) {
        return Err(failure(["expected ", HOST, " Rust host"].concat()));
    }
    let engine = resolve_godot(explicit, &|name| env::var_os(name))?;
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
    fs::create_dir_all(ADDON_BIN)?;
    fs::copy(
        target_dir().join(profile).join(library("frameworks")),
        addon_library(),
    )?;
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
    Ok(target.join("debug").join(library("frameworks")))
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
    fs::create_dir_all(ADDON_BIN)?;
    fs::copy(built, addon_library())?;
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
    place_development(
        &development_target()
            .join("debug")
            .join(library("frameworks")),
    )?;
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

#[cfg(test)]
mod tests {
    use super::{addon_library, library, native_host, resolve_godot, runnable};
    use std::ffi::OsString;
    use std::fs;
    use std::io;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::{Path, PathBuf};

    /// A file called `name` in `folder`, with the permissions `mode`.
    fn program(folder: &Path, name: &str, mode: u32) -> io::Result<PathBuf> {
        fs::create_dir_all(folder)?;
        let path = folder.join(name);
        fs::write(&path, "")?;
        fs::set_permissions(&path, fs::Permissions::from_mode(mode))?;
        Ok(path)
    }

    #[test]
    fn the_library_and_the_host_are_those_of_linux() {
        assert_eq!(library("frameworks"), "libframeworks.so");
        assert_eq!(
            addon_library(),
            Path::new("project/addons/frameworks/bin/libframeworks.so")
        );
        assert!(native_host("release: 1\nhost: x86_64-unknown-linux-gnu\n"));
        assert!(!native_host("host: x86_64-unknown-linux-musl\n"));
        assert!(!native_host("host: aarch64-unknown-linux-gnu\n"));
    }

    #[test]
    fn godot_is_the_one_named_and_else_the_one_on_the_path() -> io::Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/xtask-godot");
        match fs::remove_dir_all(&root) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
        fs::create_dir_all(&root)?;
        let root = root.canonicalize()?;
        let named = program(&root.join("named"), "engine", 0o755)?;
        let plain = program(&root.join("first"), "godot", 0o755)?;
        program(&root.join("first"), "godot4", 0o644)?;
        let fourth = program(&root.join("second"), "godot4", 0o755)?;
        let link = root.join("link");
        symlink(&named, &link)?;
        assert!(!runnable(&root.join("first/godot4")));
        assert!(!runnable(&root));

        let path = std::env::join_paths([root.join("first"), root.join("second")])
            .map_err(io::Error::other)?;
        let find = |explicit: Option<&Path>, set: &[(&str, &Path)]| {
            resolve_godot(explicit.map(Path::to_path_buf), &|name| {
                if name == "PATH" {
                    return Some(path.clone());
                }
                set.iter()
                    .find(|(held, _)| *held == name)
                    .map(|(_, value)| OsString::from(value))
            })
        };
        let binding = ("GDRUST_GODOT_BIN", link.as_path());
        let other = ("GODOT_EXE", plain.as_path());
        assert_eq!(find(Some(&plain), &[binding, other])?, plain);
        // The binding path is kept as written; the others are followed.
        assert_eq!(find(None, &[binding, other])?, link);
        assert_eq!(find(None, &[other])?, plain);
        assert_eq!(find(Some(&link), &[])?, named);
        assert_eq!(find(None, &[])?, fourth);
        fs::remove_file(&fourth)?;
        assert_eq!(find(None, &[])?, plain);
        fs::remove_file(&plain)?;
        assert!(find(None, &[]).is_err(), "no program to run");
        let relative = ("GDRUST_GODOT_BIN", Path::new("godot"));
        assert!(find(None, &[relative]).is_err(), "relative binding");
        assert!(find(Some(&plain), &[]).is_err(), "named and missing");
        fs::remove_dir_all(&root)
    }
}
