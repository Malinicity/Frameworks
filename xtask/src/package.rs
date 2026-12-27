//! The editor as it is given to another machine: built without the paths of
//! this one and asking only the C library a Linux system has, with the licences
//! of what it is made of. A crate whose licence is not covered stops it.

/// What the builder asks of a game library, asked of the editor too.
#[path = "../../crates/builder/src/portable.rs"]
mod portable;

use crate::process::{Runner, failure};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

const TARGET: &str = "x86_64-unknown-linux-gnu";
const BUILD: &str = "target/package/build";
pub const OUT: &str = "target/package/frameworks-editor";
/// The licence texts kept in the repository because no crate ships them.
const KEPT: &str = "crates/editor/licenses";
/// Crates of one project whose licence only the named one ships.
const FAMILIES: [(&str, &str); 1] = [("iced_", "iced")];
/// Licences that ask nothing of what is distributed as machine code alone.
const BINARY_FREE: [&str; 2] = ["BSL-1.0", "CC0-1.0"];
/// The text of MPL-2.0 is the one of the project licence, which is that same licence.
const MPL: &str = "MPL-2.0";
/// The files of the repository that are copied, by their names in the package.
const COPIED: [(&str, &str); 6] = [
    ("xtask/package/README.txt", "README.txt"),
    ("xtask/package/UPGRADE.txt", "UPGRADE.txt"),
    ("xtask/package/frameworks.desktop", "frameworks.desktop"),
    ("xtask/package/frameworks.svg", "frameworks.svg"),
    ("docs/llms.md", "docs/llms.md"),
    ("docs/SKILL.md", "docs/SKILL.md"),
];
const SUMS: &str = "SHA256SUMS.txt";

/// A dependency of the editor, by name and version.
type Crates = BTreeMap<(String, String), String>;

/// What the machine that runs the package needs.
fn requires() -> String {
    [
        "Linux x86_64 with GLIBC ",
        &newest_glibc(),
        " or newer, a Wayland or X11 desktop and a Vulkan or OpenGL driver. To compile a game \
         the editor also needs the pinned Rust toolchain, a C/C++ compiler with the C runtime \
         development files and Godot 4.8; it finds them and says what is missing.\n",
    ]
    .concat()
}

/// The newest C library the package may ask for, as `major.minor`.
fn newest_glibc() -> String {
    let (major, minor) = portable::NEWEST_GLIBC;
    [major.to_string(), minor.to_string()].join(".")
}

fn home() -> io::Result<String> {
    env::var("HOME").map_err(|_| failure("HOME is not set"))
}

fn cargo_home() -> io::Result<PathBuf> {
    match env::var_os("CARGO_HOME") {
        Some(held) => Ok(PathBuf::from(held)),
        None => Ok(Path::new(&home()?).join(".cargo")),
    }
}

fn build(runner: &mut Runner, root: &Path) -> io::Result<PathBuf> {
    let registry = cargo_home()?;
    let flags = portable::flags(&[(&registry, "cargo"), (root, "frameworks")]);
    runner.give("CARGO_ENCODED_RUSTFLAGS", flags);
    // With a target named, the flags stay away from what runs while building.
    let args = [
        "build",
        "-p",
        "editor",
        "--release",
        "--target",
        TARGET,
        "--target-dir",
        BUILD,
    ];
    runner.cargo("package-build", &args)?;
    Ok(Path::new(BUILD).join(TARGET).join("release").join("editor"))
}

/// The binary names nothing of this machine and needs nothing another lacks.
fn inspect(binary: &Path, root: &Path) -> io::Result<()> {
    let held = fs::read(binary)?;
    for folder in [home()?, root.to_string_lossy().into_owned()] {
        if portable::names_folder(&held, &folder) {
            return Err(failure(
                ["the editor still holds the path ", &folder].concat(),
            ));
        }
    }
    let wrong = portable::unportable(&held)
        .ok_or_else(|| failure("cannot read what the editor asks of a system"))?;
    if !wrong.is_empty() {
        let wrong = wrong.join("; ");
        return Err(failure(
            ["the editor would not run on another machine: ", &wrong].concat(),
        ));
    }
    Ok(())
}

/// The crates the application and the adapter of the tools are linked from, the ones of this
/// repository apart.
fn dependencies(runner: &mut Runner) -> io::Result<Crates> {
    let mut listed = String::new();
    for package in [["-p", "editor"], ["-p", "godot_adapter"]] {
        let mut args = vec!["tree", "--locked", package[0], package[1]];
        if package[1] == "godot_adapter" {
            args.extend(["--no-default-features", "--features", "development"]);
        }
        args.extend([
            "-e", "normal", "--target", TARGET, "--prefix", "none", "-f", "{p}|{l}",
        ]);
        listed.push_str(&runner.cargo("package-crates", &args)?);
        listed.push('\n');
    }
    Ok(crates_of(&listed))
}

/// The crates of a registry that `cargo tree` listed, one `name version|licence` a line.
fn crates_of(listed: &str) -> Crates {
    let mut crates = Crates::new();
    for line in listed.lines() {
        let Some((package, licence)) = line.split_once('|') else {
            continue;
        };
        // A crate of this repository says where it is.
        if package.contains(" (/") {
            continue;
        }
        let mut words = package.split_whitespace();
        if let (Some(name), Some(version)) = (words.next(), words.next()) {
            let version = version.trim_start_matches('v');
            let licence = licence.trim_end_matches(" (*)").to_owned();
            crates.insert((name.to_owned(), version.to_owned()), licence);
        }
    }
    crates
}

/// The licence files a crate ships.
fn shipped(name: &str, version: &str) -> io::Result<Vec<PathBuf>> {
    let sources = cargo_home()?.join("registry").join("src");
    let folder = [name, "-", version].concat();
    let mut files = Vec::new();
    for index in fs::read_dir(sources)? {
        let held = index?.path().join(&folder);
        if !held.is_dir() {
            continue;
        }
        for item in fs::read_dir(held)? {
            let path = item?.path();
            let named = path.file_name().and_then(|name| name.to_str());
            let named = named.map(str::to_ascii_lowercase);
            let legal = named.is_some_and(|name| {
                ["licen", "copying", "unlicense", "notice"]
                    .iter()
                    .any(|start| name.starts_with(start))
            });
            if legal && path.is_file() {
                files.push(path);
            }
        }
        break;
    }
    files.sort();
    Ok(files)
}

fn copy_into(files: &[PathBuf], folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    for file in files {
        let name = file.file_name().ok_or_else(|| failure("unnamed file"))?;
        fs::copy(file, folder.join(name))?;
    }
    Ok(())
}

/// Where the source of a crate of the registry is, as MPL-2.0 asks to be told.
fn source(name: &str, version: &str) -> String {
    let registry = "    source: https://crates.io/api/v1/crates/";
    [registry, name, "/", version, "/download\n"].concat()
}

/// Gather the licence texts and say which covers each crate.
fn licences(crates: &Crates, out: &Path) -> io::Result<String> {
    let texts = out.join("licenses");
    let mut apache = None;
    for (name, version) in crates.keys() {
        let files = shipped(name, version)?;
        let found = files.into_iter().find(|file| {
            let named = file.file_name().and_then(|name| name.to_str());
            named.is_some_and(|name| name.eq_ignore_ascii_case("LICENSE-APACHE"))
        });
        if let Some(found) = found {
            apache = Some(found);
            break;
        }
    }
    let apache = apache.ok_or_else(|| failure("no crate ships the Apache-2.0 text"))?;
    copy_into(&[apache], &texts.join("apache-2.0"))?;
    let mut notices = String::from(
        "The editor is Frameworks, under MPL-2.0 (LICENSE): its source is at \
         https://github.com/Malinicity/Frameworks, at the revision in MANIFEST.txt. It is built \
         from these crates and the Rust standard library (MIT or Apache-2.0). Those under \
         MPL-2.0 are used unmodified, in Source Code Form available at the address under \
         each.\n\n",
    );
    let mut uncovered = Vec::new();
    let mut mpl = false;
    for ((name, version), licence) in crates {
        let mut files = shipped(name, version)?;
        let mut folder = [name, "-", version].concat();
        if files.is_empty()
            && let Some((_, parent)) = FAMILIES.iter().find(|(start, _)| name.starts_with(start))
        {
            let held = crates.keys().find(|(name, _)| name == parent);
            if let Some((parent, version)) = held {
                files = shipped(parent, version)?;
                folder = [parent, "-", version].concat();
            }
        }
        let covered = if !files.is_empty() {
            copy_into(&files, &texts.join(&folder))?;
            ["licenses/", &folder].concat()
        } else if licence.contains("Apache-2.0") {
            String::from("under Apache-2.0, licenses/apache-2.0")
        } else if licence == MPL {
            mpl = true;
            String::from("licenses/mpl-2.0")
        } else if BINARY_FREE.contains(&licence.as_str()) {
            String::from("asks no notice of machine code")
        } else {
            uncovered.push([name, " ", version, " (", licence, ")"].concat());
            continue;
        };
        let line = [name, " ", version, " · ", licence, " · ", &covered, "\n"].concat();
        notices.push_str(&line);
        if licence.contains(MPL) {
            notices.push_str(&source(name, version));
        }
    }
    if mpl {
        copy_into(&[PathBuf::from("LICENSE")], &texts.join("mpl-2.0"))?;
    }
    if !uncovered.is_empty() {
        let listed = uncovered.join(", ");
        return Err(failure(["no licence text for ", &listed].concat()));
    }
    Ok(notices)
}

/// The value of the line `name = "value"` of a small file.
fn quoted<'t>(text: &'t str, name: &str) -> Option<&'t str> {
    text.lines().find_map(|line| {
        let value = line.strip_prefix(name)?.trim_start().strip_prefix('=')?;
        value.trim().strip_prefix('"')?.strip_suffix('"')
    })
}

/// What this package is: its version and revision, what it runs on and how it
/// was built.
fn manifest(runner: &mut Runner, crates: &Crates) -> io::Result<String> {
    let git = Path::new("git");
    let revision = runner.run("package-revision", git, &["rev-parse", "HEAD"], 30)?;
    let changes = runner.run("package-changes", git, &["status", "--porcelain"], 60)?;
    let pinned = fs::read_to_string("rust-toolchain.toml")?;
    let toolchain =
        quoted(&pinned, "channel").ok_or_else(|| failure("rust-toolchain.toml pins no channel"))?;
    // What the preparation of this run asked the engine it builds against.
    let engine = fs::read_to_string(Path::new("artifacts/local").join("godot.log"))?;
    let engine = engine
        .lines()
        .map(str::trim)
        .find(|line| line.starts_with("4."))
        .ok_or_else(|| failure("the engine gave no version"))?;
    let gdext = crates
        .keys()
        .find(|(name, _)| name == "godot")
        .ok_or_else(|| failure("the adapter links no godot crate"))?;
    Ok([
        "version: ",
        env!("CARGO_PKG_VERSION"),
        "\nrevision: ",
        revision.trim(),
        if changes.trim().is_empty() {
            ""
        } else {
            " with local changes"
        },
        "\ntarget: ",
        TARGET,
        "\nrust: ",
        toolchain,
        "\ngodot: ",
        engine,
        "\nabi: GDExtension, compatibility_minimum 4.8, godot-rust ",
        &gdext.1,
        " with api-custom\nc runtime: the system's, nothing newer than GLIBC ",
        &newest_glibc(),
        "\neditor: default features\n\
         libframeworks_development.so: godot_adapter, no default features, development\n",
    ]
    .concat())
}

/// Every file under `folder`, by its path from it with `/`.
pub fn packaged(folder: &Path, inside: &str, found: &mut Vec<String>) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_str().ok_or_else(|| failure("unnamed file"))?;
        let name = [inside, name].concat();
        if entry.file_type()?.is_dir() {
            packaged(&entry.path(), &[&name, "/"].concat(), found)?;
        } else {
            found.push(name);
        }
    }
    found.sort_unstable();
    Ok(())
}

/// The SHA-256 of every file of the package, as `sha256sum --check` reads it.
fn sums(out: &Path) -> io::Result<String> {
    let mut files = Vec::new();
    packaged(out, "", &mut files)?;
    let ran = Command::new("sha256sum")
        .args(["--binary", "--"])
        .args(&files)
        .current_dir(out)
        .output()?;
    if !ran.status.success() {
        let said = String::from_utf8_lossy(&ran.stderr);
        return Err(failure(["sha256sum failed: ", said.trim()].concat()));
    }
    String::from_utf8(ran.stdout).map_err(|_| failure("sha256sum answered something else"))
}

/// The manual `Help › Documentation` opens, kept where the editor looks for it.
fn manual(root: &Path, out: &Path) -> io::Result<()> {
    let under = |folder: &Path, name: &str| {
        name.split('/')
            .fold(folder.to_path_buf(), |path, part| path.join(part))
    };
    let from = root.join("docs").join("manual");
    let to = out.join("docs").join("manual");
    let mut pages = Vec::new();
    packaged(&from, "", &mut pages)?;
    for page in pages {
        let copy = under(&to, &page);
        if let Some(folder) = copy.parent() {
            fs::create_dir_all(folder)?;
        }
        fs::copy(under(&from, &page), copy)?;
    }
    Ok(())
}

pub fn package(runner: &mut Runner) -> io::Result<()> {
    let root = env::current_dir()?;
    let binary = build(runner, &root)?;
    inspect(&binary, &root)?;
    let out = Path::new(OUT);
    // What an earlier packaging left is not part of this one.
    match fs::remove_dir_all(out) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    fs::create_dir_all(out)?;
    // The library the tools of the application run in: built here, with the same flags, target
    // and engine version, and never one found by a search.
    runner.cargo(
        "package-development",
        &[
            "build",
            "-p",
            "godot_adapter",
            "--no-default-features",
            "--features",
            "development",
            "--release",
            "--target",
            TARGET,
            "--target-dir",
            BUILD,
        ],
    )?;
    let adapter = Path::new(BUILD)
        .join(TARGET)
        .join("release")
        .join("libframeworks.so");
    inspect(&adapter, &root)?;
    fs::copy(&adapter, out.join("libframeworks_development.so"))?;
    let crates = dependencies(runner)?;
    let notices = licences(&crates, out)?;
    fs::write(out.join("NOTICES.txt"), notices)?;
    fs::write(out.join("REQUIRES.txt"), requires())?;
    fs::copy(&binary, out.join("editor"))?;
    let kept = Path::new(KEPT).join("LICENSE.chromium");
    fs::copy(kept, out.join("licenses").join("LICENSE.chromium"))?;
    for file in ["LICENSE", "THIRD_PARTY.md"] {
        fs::copy(file, out.join(file))?;
    }
    fs::create_dir_all(out.join("docs"))?;
    manual(&root, out)?;
    for (from, to) in COPIED {
        fs::copy(from, out.join(to))?;
    }
    let manifest = manifest(runner, &crates)?;
    fs::write(out.join("MANIFEST.txt"), manifest)?;
    fs::write(out.join(SUMS), sums(out)?)?;
    let count = crates.len().to_string();
    runner.note(&["Packaged in ", OUT, " · ", &count, " crates"].concat())
}

#[cfg(test)]
mod tests;
