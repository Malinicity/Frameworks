//! The C compiler driver that links a game library, and the files of the C
//! library it links with. The driver itself is asked where each one is, and it
//! is taken only when all of them are there. Nothing is installed from here:
//! what is missing is named.

use super::findings::{Component, Finding, FindingKind, Refusal};
use super::{PATIENCE, disown, last_words, toolchain};
use crate::run::{Failure, capture};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

/// The one target, as a literal that other literals can be made of.
macro_rules! target {
    () => {
        "x86_64-unknown-linux-gnu"
    };
}
pub(super) use target;

pub(crate) const TARGET: &str = target!();
/// The variable that names the linker of the one target.
pub(super) const LINKER_VARIABLE: &str = "CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER";
/// The driver looked for on the search path.
const DRIVER: &str = "cc";
/// The C library itself, which says its version when it is run.
const C_LIBRARY: &str = "libc.so.6";
/// What starts and ends a program or a library, then the libraries the
/// standard library asks the linker for, each with the package that has it.
pub(super) const FILES: [(&str, &str); 16] = [
    ("Scrt1.o", "glibc"),
    ("crti.o", "glibc"),
    ("crtn.o", "glibc"),
    ("crtbeginS.o", "gcc"),
    ("crtendS.o", "gcc"),
    ("libgcc_s.so", "gcc"),
    ("libgcc_s.so.1", "gcc"),
    ("libc.so", "glibc"),
    (C_LIBRARY, "glibc"),
    ("libc_nonshared.a", "glibc"),
    ("libm.so", "glibc"),
    ("libm.so.6", "glibc"),
    ("libutil.a", "glibc"),
    ("librt.a", "glibc"),
    ("libpthread.a", "glibc"),
    ("libdl.a", "glibc"),
];

/// A validated linker and what it links with.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Native {
    pub linker: PathBuf,
    /// The version of the compiler driver.
    pub linker_version: String,
    /// The version of the C library.
    pub version: String,
    /// The startup objects and libraries a link takes.
    pub files: Vec<PathBuf>,
}

fn lacking(component: Component, kind: FindingKind, detail: &[&str]) -> Refusal {
    Finding::new(component, kind, detail.concat()).into()
}

/// Ask `program` something from `dir`, as a build would run it and in the
/// language its answer can be read in.
fn ask(
    program: &Path,
    arguments: &[&str],
    dir: &Path,
    component: Component,
    cancel: &AtomicBool,
) -> Result<(String, String), Refusal> {
    let mut command = Command::new(program);
    command.args(arguments).current_dir(dir);
    disown(&mut command);
    command.env("LC_ALL", "C");
    let shown = program.to_string_lossy();
    match capture(command, cancel, PATIENCE) {
        Ok(answer) if answer.success => Ok((answer.stdout, answer.stderr)),
        Ok(answer) => Err(lacking(
            component,
            FindingKind::Unusable,
            &[&shown, " failed: ", last_words(&answer.stderr)],
        )),
        Err(Failure::Cancelled) => Err(Failure::Cancelled.into()),
        Err(Failure::Process(error)) => Err(lacking(
            component,
            FindingKind::Unusable,
            &[&shown, " cannot be run: ", &error.to_string()],
        )),
    }
}

/// The version `cc -v` states, when it is GCC or Clang making programs for
/// this system.
pub(super) fn driver(told: &str) -> Result<&str, FindingKind> {
    let version = told
        .lines()
        .find_map(|line| {
            line.strip_prefix("gcc version ")
                .or_else(|| line.split_once("clang version ").map(|held| held.1))
        })
        .and_then(|held| held.split_whitespace().next())
        .ok_or(FindingKind::Unusable)?;
    let target = told
        .lines()
        .find_map(|line| line.strip_prefix("Target: "))
        .ok_or(FindingKind::Unusable)?;
    let mut parts = target.trim().split('-');
    let ours = parts.next() == Some("x86_64")
        && target.contains("-linux")
        && matches!(parts.next_back(), Some("linux" | "gnu"));
    ours.then_some(version).ok_or(FindingKind::Incompatible)
}

/// The version the GNU C library says it is.
pub(super) fn release(told: &str) -> Option<&str> {
    let (_, after) = told.lines().next()?.split_once("release version ")?;
    let version = after.split_whitespace().next()?.trim_end_matches('.');
    (!version.is_empty()).then_some(version)
}

/// Where `cc` says each file a link takes is; every one that is not there is
/// told.
fn files(cc: &Path, dir: &Path, cancel: &AtomicBool) -> Result<Vec<PathBuf>, Refusal> {
    let mut found = Vec::new();
    let mut missing = Vec::new();
    for (name, package) in FILES {
        let asked = ["-print-file-name=", name].concat();
        let (told, _) = ask(cc, &[&asked], dir, Component::SystemLibraries, cancel)?;
        // A file it does not have is told back by its name alone.
        let path = PathBuf::from(told.trim());
        if path.is_absolute() && path.is_file() {
            found.push(path);
        } else {
            let why = [name, " was not found; install ", package].concat();
            let component = Component::SystemLibraries;
            missing.push(Finding::new(component, FindingKind::Missing, why));
        }
    }
    if missing.is_empty() {
        Ok(found)
    } else {
        Err(Refusal::Lacks(missing))
    }
}

/// Take the driver at `cc` only when it is a C compiler for this system and
/// the C library it links with is whole.
pub(super) fn validate(cc: &Path, dir: &Path, cancel: &AtomicBool) -> Result<Native, Refusal> {
    let (_, told) = ask(cc, &["-v"], dir, Component::Linker, cancel)?;
    let linker_version = driver(&told).map_err(|kind| {
        let why = " is not a GCC or Clang that makes programs for x86_64 Linux";
        lacking(Component::Linker, kind, &[&cc.to_string_lossy(), why])
    })?;
    let files = files(cc, dir, cancel)?;
    let library = files
        .iter()
        .find(|path| path.file_name().is_some_and(|name| name == C_LIBRARY));
    let version = match library {
        Some(library) => {
            let (told, _) = ask(library, &[], dir, Component::SystemLibraries, cancel)?;
            release(&told).map(String::from)
        }
        None => None,
    };
    let version = version.ok_or_else(|| {
        let why = "the C library is not the GNU one; install glibc";
        lacking(Component::SystemLibraries, FindingKind::Unusable, &[why])
    })?;
    Ok(Native {
        linker: cc.to_path_buf(),
        linker_version: String::from(linker_version),
        version,
        files,
    })
}

/// The driver on the search path, validated from the private folder `dir`.
pub(super) fn resolve(dir: &Path, cancel: &AtomicBool) -> Result<Native, Refusal> {
    let cc = toolchain::on_path(DRIVER).ok_or_else(|| {
        let why = "there is no cc on the search path; install gcc";
        lacking(Component::Linker, FindingKind::Missing, &[why])
    })?;
    validate(&cc, dir, cancel)
}
