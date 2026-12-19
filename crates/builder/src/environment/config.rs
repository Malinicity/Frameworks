//! What a user's own Cargo configuration and variables may and may not change.
//! A build is made with the validated tools and the approved sources, or not
//! at all; nothing of the user's is edited to get there.

use super::findings::{Component, Finding, FindingKind, Refusal};
use super::msvc;
use compiler::Fnv;
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use toml_edit::{Document, Item};

/// The tables of a configuration file that cannot change the library built.
const HARMLESS: [&str; 14] = [
    "alias",
    "cache",
    "cargo-new",
    "credential-alias",
    "doc",
    "future-incompat-report",
    "gc",
    "http",
    "install",
    "net",
    "registries",
    "registry",
    "resolver",
    "term",
];

/// The keys of `[build]` that only say where and how fast to build.
const BUILD_KEYS: [&str; 5] = [
    "build-dir",
    "dep-info-basedir",
    "incremental",
    "jobs",
    "target-dir",
];

/// `name` down to the first value under `item`; a table with nothing in it
/// sets nothing.
fn setting(name: String, item: &Item) -> Option<String> {
    match item.as_table_like() {
        Some(table) => table
            .iter()
            .find_map(|(key, held)| setting([&name, ".", key].concat(), held)),
        None => Some(name),
    }
}

/// The first setting of a configuration file that could change the programs,
/// sources or flags of a build, by its whole name, or why it is not TOML.
pub(super) fn changes_the_build(text: &str) -> Result<Option<String>, String> {
    let document = Document::parse(text).map_err(|error| error.to_string())?;
    let mut held = document.as_table().iter();
    Ok(held.find_map(|(key, item)| {
        if HARMLESS.contains(&key) {
            return None;
        }
        match item.as_table_like() {
            Some(build) if key == "build" => build
                .iter()
                .filter(|(held, _)| !BUILD_KEYS.contains(held))
                .find_map(|(held, value)| setting([key, ".", held].concat(), value)),
            _ => setting(key.to_string(), item),
        }
    }))
}

/// Why the configuration `text` of `file` cannot be built with.
fn refusal(file: &Path, text: &str) -> Option<String> {
    let file = file.to_string_lossy();
    match changes_the_build(text) {
        Ok(None) => None,
        Ok(Some(setting)) => {
            let why = ", which changes how a game library is built";
            Some([&file, " sets ", &setting, why].concat())
        }
        Err(cause) => Some([&file, " cannot be read: ", &cause].concat()),
    }
}

/// The variable spelling of a key of `[build]`.
fn variable(key: &str) -> String {
    key.replace('-', "_").to_ascii_uppercase()
}

/// Whether the variable `name`, in capitals, would put another program, target
/// or linker in the place of the validated ones, or change what they make. It
/// is left out of the child: a game library is built with no compiler flag and
/// no profile setting of the user's. Of `CARGO_BUILD_*` only where and how
/// fast to build is inherited.
pub(super) fn conflicting(name: &str) -> bool {
    match name {
        "RUSTC"
        | "RUSTC_WRAPPER"
        | "RUSTC_WORKSPACE_WRAPPER"
        | "RUSTC_BOOTSTRAP"
        | "RUSTFLAGS"
        | "CARGO_ENCODED_RUSTFLAGS"
        | "LINK"
        | "_LINK_"
        | "CL"
        | "_CL_" => true,
        _ => match name.strip_prefix("CARGO_BUILD_") {
            Some(key) => !BUILD_KEYS.iter().any(|held| variable(held) == key),
            None => {
                name.starts_with("CARGO_PROFILE_")
                    || (name.starts_with("CARGO_TARGET_") && name != "CARGO_TARGET_DIR")
            }
        },
    }
}

/// The inherited variables that are part of what identifies a build, by the
/// name Windows compares them by.
fn counts(name: &str) -> bool {
    msvc::KIT.contains(&name) || name.starts_with("CARGO_BUILD_")
}

/// The configuration files Cargo reads for a build in `dir`, under its given
/// and its resolved name.
fn configurations(dir: &Path, home: Option<PathBuf>) -> Vec<PathBuf> {
    let resolved = fs::canonicalize(dir).ok();
    let mut homes: Vec<PathBuf> = dir
        .ancestors()
        .chain(resolved.iter().flat_map(|held| held.ancestors()))
        .map(|held| held.join(".cargo"))
        .collect();
    homes.extend(home);
    homes.sort();
    homes.dedup();
    homes
        .iter()
        .flat_map(|held| [held.join("config"), held.join("config.toml")])
        .collect()
}

/// Cargo's folder as `told` by its variable from `base`, or the one of the
/// user. Cargo reads a relative one from its own folder, which is another for
/// every build: it is made absolute here and every child is given this one.
pub(super) fn home(base: &Path, told: Option<OsString>, user: Option<OsString>) -> Option<PathBuf> {
    told.filter(|held| !held.is_empty())
        .map(|held| base.join(held))
        .or_else(|| user.map(|held| PathBuf::from(held).join(".cargo")))
}

pub(super) fn cargo_home() -> Option<PathBuf> {
    let base = std::env::current_dir().ok()?;
    let held = std::env::var_os;
    home(&base, held("CARGO_HOME"), held("USERPROFILE"))
}

/// The options of this moment, as their digest: the configuration files that
/// apply, refused when one could change the library, and the variables the
/// child of `msvc` sees.
pub(super) fn options(dir: &Path, msvc: &msvc::Msvc) -> Result<u64, Refusal> {
    let mut hash = Fnv::new();
    for file in configurations(dir, cargo_home()) {
        match fs::read(&file) {
            Ok(bytes) => {
                if let Some(why) = refusal(&file, &String::from_utf8_lossy(&bytes)) {
                    let kind = FindingKind::Incompatible;
                    return Err(Finding::new(Component::Cargo, kind, why).into());
                }
                hash.blob(file.as_os_str().as_encoded_bytes());
                hash.blob(&bytes);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.into()),
        }
    }
    let mut seen: Vec<(String, OsString)> = std::env::vars_os()
        .map(|(name, value)| (name.to_string_lossy().to_ascii_uppercase(), value))
        .filter(|(name, _)| !conflicting(name))
        .filter(|(name, _)| msvc.vars.get(name).is_none())
        .chain(
            msvc.vars
                .iter()
                .map(|(name, value)| (name.to_ascii_uppercase(), value.to_os_string())),
        )
        .filter(|(name, _)| counts(name))
        .collect();
    seen.sort();
    for (name, value) in seen {
        hash.blob(name.as_bytes());
        hash.blob(value.as_encoded_bytes());
    }
    Ok(hash.finish())
}
