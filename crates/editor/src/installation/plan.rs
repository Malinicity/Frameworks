//! What this machine lacks and what the installer will do about it. What a
//! build lacks is asked of the editor itself (`editor requirements`), so there
//! is one check.

use super::places::Places;
use super::system::{self, Family, Need};
use std::fs;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub(super) const RUSTUP: &str = "1.29.4";
const LICENSES: &str = "https://www.rust-lang.org/policies/licenses";
const GODOT_LICENSE: &str = "https://godotengine.org/license/";

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Plan {
    /// Whether the check of the editor answered.
    pub checked: bool,
    pub rustup: bool,
    pub toolchain: bool,
    pub godot: bool,
    /// What the user installs.
    pub system: Vec<Need>,
    pub family: Family,
}

impl Plan {
    /// Read the report of `editor requirements` for the system under `root`.
    pub(super) fn of(report: Option<&str>, places: &Places, root: &Path) -> Self {
        let lacks = |name: &str| {
            let line = ["missing ", name].concat();
            report.is_some_and(|report| report.lines().any(|held| held == line))
        };
        let toolchain = ["rustup", "rust", "cargo", "dependencies"]
            .into_iter()
            .any(lacks);
        let rustup = toolchain && places.rustup().is_none();
        let godot = lacks("godot");
        let compiler = lacks("linker") || lacks("system-libraries");
        Self {
            checked: report.is_some(),
            rustup,
            toolchain,
            godot,
            system: system::lacking(places, root, compiler, rustup || godot, godot),
            family: system::family(root),
        }
    }

    /// Whether there is anything the installer itself can install.
    pub(super) const fn installs(&self) -> bool {
        self.rustup || self.toolchain || self.godot
    }

    pub(super) fn command(&self) -> Option<String> {
        self.family.command(&self.system)
    }

    /// The text of the requirements page.
    pub(super) fn describe(&self) -> String {
        if !self.checked {
            return String::from(
                "This computer could not be checked. Frameworks will be installed; its \
                 Preferences check and set up what a build needs.",
            );
        }
        let mut lines = String::new();
        let mut add = |what: &str, terms: &str| {
            lines.extend(["- ", what, "\n  License terms: ", terms, "\n\n"]);
        };
        if self.rustup {
            let what = ["rustup ", RUSTUP, ", from static.rust-lang.org"].concat();
            add(&what, LICENSES);
        }
        if self.toolchain {
            add(
                "Rust 1.100.1 and the libraries a game is built from (about 1 GB), through \
                 rustup. Your default toolchain stays as it is.",
                LICENSES,
            );
        }
        if self.godot {
            add(
                "Godot 4.8 (67 MB), from github.com/godotengine, inside the Frameworks folder",
                GODOT_LICENSE,
            );
        }
        if !lines.is_empty() {
            lines.insert_str(0, "Missing on this computer:\n\n");
        }
        if !self.system.is_empty() {
            lines.push_str(
                "System packages you install yourself (Frameworks never asks for administrator \
                 rights):\n\n",
            );
            for need in &self.system {
                lines.extend(["- ", need.told(), "\n"]);
            }
            match self.command() {
                Some(command) => lines.extend(["\n    ", &command, "\n\n"]),
                None => lines.push_str("\nInstall them with your distribution's packages.\n\n"),
            }
            lines.push_str("Then check again.\n");
        }
        if lines.is_empty() {
            return String::from(
                "Everything Frameworks needs to build games is already installed.",
            );
        }
        lines
    }
}

/// A folder of this process that only its user can enter.
pub(super) fn private_folder() -> std::io::Result<PathBuf> {
    let time = SystemTime::now().duration_since(UNIX_EPOCH);
    let time = time.map_or(0, |held| held.as_nanos());
    let name = [
        "frameworks-setup-",
        &std::process::id().to_string(),
        "-",
        &time.to_string(),
    ]
    .concat();
    let folder = std::env::temp_dir().join(name);
    fs::DirBuilder::new().mode(0o700).create(&folder)?;
    Ok(folder)
}

/// The report of the editor in `program`, for an installation into `folder`.
pub(super) fn report(program: &Path, folder: &Path) -> Option<String> {
    let held = private_folder().ok()?;
    let file = held.join("requirements.txt");
    let mut command = Command::new(program);
    command.args(["requirements", "--report"]).arg(&file);
    command.arg("--into").arg(folder);
    let ran = command
        .output()
        .ok()
        .is_some_and(|told| told.status.success());
    let report = ran.then(|| fs::read_to_string(&file).ok()).flatten();
    _ = fs::remove_dir_all(held);
    report
}
