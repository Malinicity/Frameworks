//! The pinned Rust toolchain: rustup where it is, else an installation of its
//! own, and in both cases absolute programs that are asked what they are. A
//! rustup proxy is never run for a toolchain that is not installed, so nothing
//! is downloaded by looking.

use super::findings::{Component, Finding, FindingKind, Refusal};
use super::{PATIENCE, TARGET, TOOLCHAIN, cargo_home};
use crate::run::capture;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

/// The variable that makes rustup use one toolchain.
pub(super) const SELECTED: &str = "RUSTUP_TOOLCHAIN";

/// The value a `-vV` answer states for `key`.
fn stated<'a>(told: &'a str, key: &str) -> Option<&'a str> {
    told.lines()
        .find_map(|line| line.strip_prefix(key).map(str::trim))
}

/// Whether a `-vV` answer is the pinned release for this host.
pub(super) fn pinned(told: &str) -> Result<(), FindingKind> {
    let (Some(release), Some(host)) = (stated(told, "release:"), stated(told, "host:")) else {
        return Err(FindingKind::Unusable);
    };
    if release != TOOLCHAIN || host != TARGET {
        return Err(FindingKind::Incompatible);
    }
    Ok(())
}

/// The name rustup gives the pinned toolchain.
pub(super) fn name() -> String {
    [TOOLCHAIN, "-", TARGET].concat()
}

/// Whether `rustup toolchain list` names the pinned toolchain.
pub(super) fn listed(told: &str) -> bool {
    let wanted = name();
    told.lines()
        .any(|line| line.split_whitespace().next() == Some(wanted.as_str()))
}

/// `program` in the first folder of the search path that has it. A relative
/// folder would be found from wherever this program was started, so it is not
/// looked in.
pub(super) fn on_path(program: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .filter(|held| held.is_absolute())
        .map(|held| held.join(program))
        .find(|held| held.is_file())
}

/// rustup where it installs itself, else on the search path.
pub(super) fn rustup() -> Option<PathBuf> {
    let homes = [
        cargo_home(),
        std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cargo")),
    ];
    homes
        .into_iter()
        .flatten()
        .map(|home| home.join("bin").join("rustup"))
        .find(|held| held.is_file())
        .or_else(|| on_path("rustup"))
}

/// The programs of the pinned toolchain and what they say they are.
#[derive(Clone, Debug)]
pub(super) struct Rust {
    pub rustc: PathBuf,
    pub cargo: PathBuf,
    /// Where the standard library of the target is.
    pub libraries: PathBuf,
    pub text: String,
}

/// Ask `program` something from `dir`, where no override file applies.
fn ask(
    program: &Path,
    arguments: &[&str],
    dir: &Path,
    cancel: &AtomicBool,
) -> Result<Option<String>, Refusal> {
    let mut command = Command::new(program);
    command
        .args(arguments)
        .current_dir(dir)
        .env(SELECTED, name())
        .env("RUSTUP_AUTO_INSTALL", "0");
    let answer = capture(command, cancel, PATIENCE)?;
    Ok(answer.success.then_some(answer.stdout))
}

/// The paths rustup gives the programs of the installed pinned toolchain.
fn through_rustup(rustup: &Path, dir: &Path, cancel: &AtomicBool) -> Result<[PathBuf; 2], Refusal> {
    let list = ask(rustup, &["toolchain", "list"], dir, cancel)?.ok_or_else(|| {
        lacking(
            Component::Rustup,
            FindingKind::Unusable,
            "rustup cannot list",
        )
    })?;
    if !listed(&list) {
        let why = ["the toolchain ", &name(), " is not installed"].concat();
        let other = list.lines().any(|line| line.contains("-unknown-linux-"));
        let kind = if other {
            FindingKind::Incompatible
        } else {
            FindingKind::Missing
        };
        return Err(lacking(Component::Rust, kind, &why));
    }
    let mut programs = [PathBuf::new(), PathBuf::new()];
    for (at, (tool, component)) in [("rustc", Component::Rust), ("cargo", Component::Cargo)]
        .into_iter()
        .enumerate()
    {
        let arguments = ["which", "--toolchain", &name(), tool];
        let path = ask(rustup, &arguments, dir, cancel)?
            .map(|told| PathBuf::from(told.trim()))
            .filter(|path| path.is_absolute() && path.is_file())
            .ok_or_else(|| lacking(component, FindingKind::Missing, tool))?;
        if let Some(held) = programs.get_mut(at) {
            *held = path;
        }
    }
    Ok(programs)
}

fn lacking(component: Component, kind: FindingKind, detail: &str) -> Refusal {
    Finding::new(component, kind, detail).into()
}

/// The pinned toolchain of this machine, asked from the private folder `dir`.
pub(super) fn resolve(dir: &Path, cancel: &AtomicBool) -> Result<Rust, Refusal> {
    let [rustc, cargo] = match rustup() {
        Some(rustup) => through_rustup(&rustup, dir, cancel)?,
        None => match (on_path("rustc"), on_path("cargo")) {
            (Some(rustc), Some(cargo)) => [rustc, cargo],
            _ => {
                return Err(Refusal::Lacks(vec![
                    Finding::new(Component::Rustup, FindingKind::Missing, "rustup"),
                    Finding::new(Component::Rust, FindingKind::Missing, "rustc"),
                ]));
            }
        },
    };
    let mut text = String::new();
    for (program, component) in [(&rustc, Component::Rust), (&cargo, Component::Cargo)] {
        let told = ask(program, &["-vV"], dir, cancel)?
            .ok_or_else(|| lacking(component, FindingKind::Unusable, "it did not answer"))?;
        if let Err(kind) = pinned(&told) {
            let version = stated(&told, "release:").map_or("unknown", |held| held);
            return Err(lacking(component, kind, version));
        }
        text.push_str(&told);
    }
    let arguments = ["--print", "target-libdir", "--target", TARGET];
    let libraries = ask(&rustc, &arguments, dir, cancel)?
        .map(|told| PathBuf::from(told.trim()))
        .filter(|libraries| libraries.is_dir())
        .ok_or_else(|| {
            let why = ["no standard library for ", TARGET].concat();
            lacking(Component::Rust, FindingKind::Unusable, &why)
        })?;
    Ok(Rust {
        rustc,
        cargo,
        libraries,
        text,
    })
}
