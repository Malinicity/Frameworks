//! The editor as it is given to another machine: built without the paths of
//! this one and without the Visual C++ redistributable, with the licences of
//! what it is made of. A crate whose licence is not covered stops it.

use crate::process::{Runner, failure};
use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const TARGET: &str = "x86_64-pc-windows-msvc";
const BUILD: &str = "target/package/build";
const OUT: &str = "target/package/frameworks-editor";
/// The licence texts kept in the repository because no crate ships them.
const KEPT: &str = "crates/editor/licenses";
/// Crates of one project whose licence only the named one ships.
const FAMILIES: [(&str, &str); 1] = [("iced_", "iced")];
/// Licences that ask nothing of what is distributed as machine code alone.
const BINARY_FREE: [&str; 2] = ["BSL-1.0", "CC0-1.0"];
/// The text of MPL-2.0 is the one of the project licence, which is that same licence.
const MPL: &str = "MPL-2.0";
const REQUIRES: &str = "Windows 11 or 10, x86_64. To compile a game the editor also needs the \
pinned Rust toolchain, the MSVC build tools, the Windows SDK and Godot 4.8; it finds them and \
says what is missing.\n";

/// A dependency of the editor, by name and version.
type Crates = BTreeMap<(String, String), String>;

fn home() -> io::Result<String> {
    env::var("USERPROFILE").map_err(|_| failure("USERPROFILE is not set"))
}

fn cargo_home() -> io::Result<PathBuf> {
    match env::var_os("CARGO_HOME") {
        Some(held) => Ok(PathBuf::from(held)),
        None => Ok(Path::new(&home()?).join(".cargo")),
    }
}

fn build(runner: &mut Runner, root: &Path) -> io::Result<PathBuf> {
    let registry = cargo_home()?;
    let flags = [
        String::from("-Ctarget-feature=+crt-static"),
        // The linker writes where the symbols are; only their name is kept.
        String::from("-Clink-arg=/PDBALTPATH:%_PDB%"),
        [
            "--remap-path-prefix=",
            &registry.to_string_lossy(),
            "=cargo",
        ]
        .concat(),
        [
            "--remap-path-prefix=",
            &root.to_string_lossy(),
            "=frameworks",
        ]
        .concat(),
    ];
    runner.give("CARGO_ENCODED_RUSTFLAGS", flags.join("\u{1f}"));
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
    Ok(Path::new(BUILD)
        .join(TARGET)
        .join("release")
        .join("editor.exe"))
}

/// Whether `held` has `needle`, written in bytes or in UTF-16, in any case.
fn holds(held: &[u8], needle: &str) -> bool {
    let lowered = needle.to_ascii_lowercase();
    let narrow = lowered.clone().into_bytes();
    let wide: Vec<u8> = lowered.encode_utf16().flat_map(u16::to_le_bytes).collect();
    [narrow, wide]
        .iter()
        .any(|wanted| held.windows(wanted.len()).any(|at| at == wanted))
}

/// The binary names nothing of this machine and needs no redistributable.
fn inspect(binary: &Path, root: &Path) -> io::Result<()> {
    let held = fs::read(binary)?.to_ascii_lowercase();
    let home = home()?;
    let root = root.to_string_lossy().into_owned();
    for needle in [&home, &root] {
        for written in [needle.clone(), needle.replace('\\', "/")] {
            if holds(&held, &written) {
                return Err(failure(
                    ["the editor still holds the path ", &written].concat(),
                ));
            }
        }
    }
    if holds(&held, "vcruntime140") {
        return Err(failure("the editor still needs the Visual C++ runtime"));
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
    let mut crates = Crates::new();
    for line in listed.lines() {
        let Some((package, licence)) = line.split_once('|') else {
            continue;
        };
        // A crate of this repository says where it is.
        if package.contains(":\\") {
            continue;
        }
        let mut words = package.split_whitespace();
        if let (Some(name), Some(version)) = (words.next(), words.next()) {
            let version = version.trim_start_matches('v');
            let licence = licence.trim_end_matches(" (*)").to_owned();
            crates.insert((name.to_owned(), version.to_owned()), licence);
        }
    }
    Ok(crates)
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
        "The editor is built from these crates and the Rust standard library \
         (MIT or Apache-2.0).\n\n",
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

fn sums(runner: &mut Runner, out: &Path, files: &[&str]) -> io::Result<String> {
    let mut sums = String::new();
    for file in files {
        let path = out.join(file).to_string_lossy().into_owned();
        let args = ["-hashfile", &path, "SHA256"];
        let said = runner.run("package-sums", Path::new("certutil"), &args, 60)?;
        let sum = said.lines().nth(1);
        let sum = sum.ok_or_else(|| failure("certutil gave no hash"))?;
        sums.push_str(&[sum.trim(), " *", file, "\n"].concat());
    }
    Ok(sums)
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
        .join("frameworks.dll");
    inspect(&adapter, &root)?;
    fs::copy(&adapter, out.join("frameworks_development.dll"))?;
    let crates = dependencies(runner)?;
    let notices = licences(&crates, out)?;
    fs::write(out.join("NOTICES.txt"), notices)?;
    fs::write(out.join("REQUIRES.txt"), REQUIRES)?;
    fs::copy(&binary, out.join("editor.exe"))?;
    let kept = Path::new(KEPT).join("LICENSE.chromium");
    fs::copy(kept, out.join("licenses").join("LICENSE.chromium"))?;
    for file in ["LICENSE", "THIRD_PARTY.md"] {
        fs::copy(file, out.join(file))?;
    }
    let files = [
        "editor.exe",
        "frameworks_development.dll",
        "LICENSE",
        "THIRD_PARTY.md",
        "NOTICES.txt",
        "REQUIRES.txt",
    ];
    let sums = sums(runner, out, &files)?;
    fs::write(out.join("SHA256SUMS.txt"), sums)?;
    let count = crates.len().to_string();
    runner.note(&["Packaged in ", OUT, " · ", &count, " crates"].concat())
}

#[cfg(test)]
mod tests {
    use super::holds;

    #[test]
    fn a_path_is_found_however_it_was_written() {
        let wide: Vec<u8> = "at c:\\users\\ada"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert!(holds(&wide, r"C:\Users\Ada"));
        assert!(holds(br"at c:\users\ada\x", r"C:\Users\Ada"));
        assert!(!holds(b"at cargo/registry", r"C:\Users\Ada"));
    }
}
