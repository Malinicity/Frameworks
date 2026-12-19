//! What a user's own Cargo configuration and variables may and may not change.
//! A build is made with the validated tools and the approved sources, or not
//! at all; nothing of the user's is edited to get there.

use super::findings::{Component, Finding, FindingKind, Refusal};
use super::msvc;
use compiler::Fnv;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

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

/// The statements of a TOML document: comments dropped, and every value that
/// spans lines kept with its key. `None` when a string or bracket never closes.
fn statements(text: &str) -> Option<Vec<String>> {
    let mut held = Vec::new();
    let mut statement = String::new();
    let mut depth = 0_usize;
    // The quote of the string being read, and whether it may span lines.
    let mut quote: Option<(char, bool)> = None;
    let mut rest = text.chars().peekable();
    while let Some(next) = rest.next() {
        if let Some((mark, long)) = quote {
            statement.push(next);
            if next == '\\' && mark == '"' {
                statement.extend(rest.next());
            } else if next == '\n' && !long {
                return None;
            } else if next == mark {
                let closes = !long || {
                    let mut after = rest.clone();
                    after.next() == Some(mark) && after.next() == Some(mark)
                };
                if closes {
                    if long {
                        statement.extend(rest.by_ref().take(2));
                    }
                    quote = None;
                }
            }
            continue;
        }
        match next {
            '#' => while rest.next_if(|held| *held != '\n').is_some() {},
            '"' | '\'' => {
                statement.push(next);
                let mut after = rest.clone();
                let long = after.next() == Some(next) && after.next() == Some(next);
                if long {
                    statement.extend(rest.by_ref().take(2));
                }
                quote = Some((next, long));
            }
            '\n' if depth == 0 => held.push(std::mem::take(&mut statement)),
            '\n' => statement.push(' '),
            _ => {
                if matches!(next, '[' | '{') {
                    depth += 1;
                } else if matches!(next, ']' | '}') {
                    depth = depth.checked_sub(1)?;
                }
                statement.push(next);
            }
        }
    }
    if quote.is_some() || depth != 0 {
        return None;
    }
    held.push(statement);
    held.retain(|statement| !statement.trim().is_empty());
    Some(held)
}

/// The parts of a dotted name up to an unquoted `=`, without their quotes, and
/// whether one was found.
fn name(text: &str) -> (Vec<String>, bool) {
    let mut parts = vec![String::new()];
    let mut quote = None;
    for next in text.chars() {
        match (quote, next) {
            (Some(mark), held) if held == mark => quote = None,
            (None, '"' | '\'') => quote = Some(next),
            (None, '=') => return (trimmed(parts), true),
            (None, '.') => parts.push(String::new()),
            _ => {
                if let Some(part) = parts.last_mut() {
                    part.push(next);
                }
            }
        }
    }
    (trimmed(parts), false)
}

fn trimmed(parts: Vec<String>) -> Vec<String> {
    parts.iter().map(|part| part.trim().to_string()).collect()
}

/// The first setting of a configuration file that could change the programs,
/// sources or flags of a build, by its whole name.
pub(super) fn changes_the_build(text: &str) -> Option<String> {
    let unreadable = || Some(String::from("unreadable"));
    let Some(statements) = statements(text) else {
        return unreadable();
    };
    let mut table = Vec::new();
    for statement in &statements {
        let statement = statement.trim();
        if statement.starts_with('[') {
            table = name(statement.trim_matches(['[', ']'])).0;
            continue;
        }
        let (key, found) = name(statement);
        if !found {
            return unreadable();
        }
        let whole: Vec<&str> = table.iter().chain(&key).map(String::as_str).collect();
        let harmless = match whole.first() {
            Some(&"build") => whole.get(1).is_some_and(|key| BUILD_KEYS.contains(key)),
            Some(first) => HARMLESS.contains(first),
            None => true,
        };
        if !harmless {
            return Some(whole.join("."));
        }
    }
    None
}

/// Whether the variable `name`, in capitals, would put another program, target
/// or linker in the place of the validated ones. It is left out of the child.
pub(super) fn conflicting(name: &str, value: &OsStr) -> bool {
    match name {
        "RUSTC"
        | "RUSTC_WRAPPER"
        | "RUSTC_WORKSPACE_WRAPPER"
        | "RUSTC_BOOTSTRAP"
        | "LINK"
        | "_LINK_"
        | "CL"
        | "_CL_"
        | "CARGO_BUILD_TARGET" => true,
        "RUSTFLAGS" | "CARGO_ENCODED_RUSTFLAGS" | "CARGO_BUILD_RUSTFLAGS" => {
            value.to_string_lossy().contains("linker")
        }
        _ => {
            name.starts_with("CARGO_BUILD_RUSTC")
                || (name.starts_with("CARGO_TARGET_") && name != "CARGO_TARGET_DIR")
        }
    }
}

/// The build options Cargo and its tools read from the environment, by the
/// name Windows compares them by. `CARGO_TARGET_DIR` only says where to put
/// the output.
fn counts(name: &str) -> bool {
    if name == "CARGO_TARGET_DIR" {
        return false;
    }
    matches!(name, "RUSTFLAGS" | "CARGO_ENCODED_RUSTFLAGS")
        || msvc::KIT.contains(&name)
        || ["CARGO_BUILD_", "CARGO_PROFILE_", "CARGO_TARGET_"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
}

/// The configuration files Cargo reads for a build in `dir`, under its given
/// and its resolved name.
fn configurations(dir: &Path) -> Vec<PathBuf> {
    let resolved = fs::canonicalize(dir).ok();
    let mut homes: Vec<PathBuf> = dir
        .ancestors()
        .chain(resolved.iter().flat_map(|held| held.ancestors()))
        .map(|held| held.join(".cargo"))
        .collect();
    homes.extend(cargo_home());
    homes.sort();
    homes.dedup();
    homes
        .iter()
        .flat_map(|held| [held.join("config"), held.join("config.toml")])
        .collect()
}

pub(super) fn cargo_home() -> Option<PathBuf> {
    std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|user| PathBuf::from(user).join(".cargo")))
}

/// The options of this moment, as their digest: the configuration files that
/// apply, refused when one could change the library, and the variables the
/// child of `msvc` sees.
pub(super) fn options(dir: &Path, msvc: &msvc::Msvc) -> Result<u64, Refusal> {
    let mut hash = Fnv::new();
    for file in configurations(dir) {
        match fs::read(&file) {
            Ok(bytes) => {
                if let Some(setting) = changes_the_build(&String::from_utf8_lossy(&bytes)) {
                    let why = [
                        &file.to_string_lossy(),
                        " sets ",
                        &setting,
                        ", which changes how a game library is built",
                    ]
                    .concat();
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
        .filter(|(name, value)| !conflicting(name, value))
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
