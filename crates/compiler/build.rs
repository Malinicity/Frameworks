//! Lists the sources of the cores a game can link, as the compiler embeds
//! them: each manifest with what it inherits from the workspace written out,
//! and each Rust file of each crate.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// In the order a manifest may depend on the ones before it.
const CORES: [&str; 9] = [
    "gas_core",
    "snapshot",
    "inventory_core",
    "quest_core",
    "dialogue_core",
    "states_core",
    "gas_godot",
    "rpg_godot",
    "states_godot",
];

type Outcome<T> = Result<T, Box<dyn std::error::Error>>;

/// The `key = value` lines of one section of a manifest.
fn section(text: &str, wanted: &str) -> Vec<(String, String)> {
    let mut inside = false;
    let mut found = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            inside = line == wanted;
        } else if inside && let Some((key, value)) = line.split_once('=') {
            found.push((key.trim().to_owned(), value.trim().to_owned()));
        }
    }
    found
}

/// A manifest of a core as a crate of its own: what it takes from the
/// workspace is written out, and what only the workspace needs is left out.
fn flat(manifest: &str, workspace: &str) -> String {
    let package = section(workspace, "[workspace.package]");
    let shared = section(workspace, "[workspace.dependencies]");
    let mut out = String::new();
    let mut table = "";
    let mut skipping = false;
    for line in manifest.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            skipping = ["[dev-dependencies", "[lints", "[[example"]
                .iter()
                .any(|start| trimmed.starts_with(start));
            table = if trimmed == "[package]" {
                "package"
            } else {
                "other"
            };
        }
        if skipping {
            continue;
        }
        let inherited = trimmed.strip_suffix(".workspace = true").and_then(|key| {
            let from = if table == "package" {
                &package
            } else {
                &shared
            };
            from.iter().find(|(held, _)| held == key)
        });
        match inherited {
            Some((key, value)) => out.push_str(&[key, " = ", value, "\n"].concat()),
            None => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }
    out
}

fn rust_files(dir: &Path, into: &mut Vec<PathBuf>) -> Outcome<()> {
    let mut entries: Vec<_> = fs::read_dir(dir)?.collect::<Result<_, _>>()?;
    entries.sort_by_key(fs::DirEntry::file_name);
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, into)?;
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            into.push(path);
        }
    }
    Ok(())
}

fn slashes(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn main() -> Outcome<()> {
    let here = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR")?);
    let crates = here.parent().ok_or("the compiler is in a workspace")?;
    let root = crates.parent().ok_or("the workspace has a root")?;
    let workspace = fs::read_to_string(root.join("Cargo.toml"))?;
    let mut out = String::from("pub(crate) const CORES: &[(&str, &str)] = &[\n");
    let mut told = std::io::stdout().lock();
    told.write_all(b"cargo:rerun-if-changed=build.rs\n")?;
    told.write_all(
        [
            "cargo:rerun-if-changed=",
            &slashes(&root.join("Cargo.toml")),
            "\n",
        ]
        .concat()
        .as_bytes(),
    )?;
    for core in CORES {
        let dir = crates.join(core);
        told.write_all(
            ["cargo:rerun-if-changed=", &slashes(&dir), "\n"]
                .concat()
                .as_bytes(),
        )?;
        let manifest = flat(&fs::read_to_string(dir.join("Cargo.toml"))?, &workspace);
        out.push_str(
            &[
                "    (\"cores/",
                core,
                "/Cargo.toml\", r####\"",
                &manifest,
                "\"####),\n",
            ]
            .concat(),
        );
        let mut files = Vec::new();
        rust_files(&dir.join("src"), &mut files)?;
        for file in files {
            let relative = slashes(file.strip_prefix(&dir)?);
            out.push_str(
                &[
                    "    (\"cores/",
                    core,
                    "/",
                    &relative,
                    "\", include_str!(\"",
                    &slashes(&file),
                    "\")),\n",
                ]
                .concat(),
            );
        }
    }
    out.push_str("];\n");
    let target = PathBuf::from(std::env::var("OUT_DIR")?).join("cores.rs");
    fs::write(target, out)?;
    Ok(())
}
