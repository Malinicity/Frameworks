//! Removing Frameworks: only what the receipt lists, never through a link and
//! never a project. What could not be removed stays in the receipt.

use super::desktop;
use super::inside;
use super::places::{Places, TOOLCHAIN};
use super::process;
use super::receipt::{Item, Receipt};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

/// What stays.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) struct Keep {
    /// What the installer installed for building games.
    pub added: bool,
    /// Preferences, recovery drafts, templates and build results.
    pub settings: bool,
}

/// What Frameworks keeps in its state folder.
const STATE: [&str; 7] = [
    "recovery",
    "build",
    "journals",
    "templates",
    "preferences.txt",
    "recent-projects.txt",
    "keyboard-shortcuts.txt",
];

fn said(path: &Path, error: &io::Error) -> String {
    [&path.to_string_lossy(), ": ", &error.to_string()].concat()
}

/// The folder of the installation the program at `program` belongs to.
pub(super) fn installed(program: &Path) -> Result<PathBuf, String> {
    let folder = program.parent().filter(|folder| Receipt::is_in(folder));
    folder.map(Path::to_path_buf).ok_or_else(|| {
        String::from("This copy of Frameworks was not put here by its installer: remove its folder")
    })
}

/// What the installer added besides Frameworks, as the user reads it.
pub(super) fn added(places: &Places, folder: &Path) -> Result<Vec<String>, String> {
    let receipt = Receipt::read(folder).map_err(|error| said(folder, &error))?;
    let engine = receipt
        .items()
        .iter()
        .any(|item| matches!(item, Item::File(path) if path.starts_with("godot/")));
    let mut shown: Vec<String> = receipt
        .items()
        .iter()
        .filter_map(|item| match item {
            Item::Toolchain => Some(["The Rust toolchain ", TOOLCHAIN].concat()),
            Item::Rustup => Some(
                [
                    "rustup, with everything in ",
                    &places.cargo_home.to_string_lossy(),
                    " and ",
                    &places.rustup_home.to_string_lossy(),
                ]
                .concat(),
            ),
            Item::Added(path) => Some(path.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect();
    if engine {
        shown.push(String::from("Godot 4.8, inside the Frameworks folder"));
    }
    Ok(shown)
}

fn gone(done: io::Result<()>, path: &Path) -> Result<(), String> {
    match done {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(said(path, &error)),
        _ => Ok(()),
    }
}

/// Remove a file, a link or a whole folder. A link is removed, never followed.
fn remove(path: &Path) -> Result<(), String> {
    match fs::symlink_metadata(path) {
        Ok(held) if held.is_dir() => gone(fs::remove_dir_all(path), path),
        Ok(_) => gone(fs::remove_file(path), path),
        Err(error) => gone(Err(error), path),
    }
}

/// `path` when it is one of rustup's folders or below one of them, reached
/// through no link.
fn of_rustup(places: &Places, path: &Path) -> Option<PathBuf> {
    [&places.cargo_home, &places.rustup_home]
        .into_iter()
        .find_map(|home| {
            let below = path.strip_prefix(home).ok()?;
            if below.as_os_str().is_empty() {
                return Some(home.clone());
            }
            inside(home, below.to_str()?, false).ok()
        })
}

pub(super) struct Removal<'a> {
    pub places: &'a Places,
    pub cancel: &'a AtomicBool,
    pub say: &'a mut dyn FnMut(&str),
}

impl Removal<'_> {
    fn rustup_run(&mut self, program: PathBuf, arguments: &[&str]) -> Result<(), String> {
        let mut command = Command::new(program);
        command
            .args(arguments)
            .env("CARGO_HOME", &self.places.cargo_home)
            .env("RUSTUP_HOME", &self.places.rustup_home);
        process::run(command, self.cancel, self.say, &mut || {})
    }

    /// One thing the installer added for building games. What cannot be told to
    /// be the same thing is left, and said.
    fn added(&mut self, item: &Item, receipt: &Receipt) -> Result<Option<String>, String> {
        let places = self.places;
        match item {
            Item::Toolchain => {
                if fs::symlink_metadata(places.toolchain_folder()).is_err() {
                    return Ok(None);
                }
                let rustup = places
                    .rustup()
                    .ok_or("rustup is gone, so the toolchain cannot be removed")?;
                (self.say)("Removing the Rust toolchain");
                self.rustup_run(rustup, &["toolchain", "uninstall", TOOLCHAIN])?;
            }
            Item::Rustup => {
                let program = places.cargo_home.join("bin/rustup");
                // Only the installation that this installer made.
                let ours = receipt.has(&Item::Added(places.cargo_home.clone()));
                if ours && program.is_file() {
                    (self.say)("Removing rustup");
                    self.rustup_run(program, &["self", "uninstall", "-y"])?;
                }
            }
            Item::Added(path) => match of_rustup(places, path) {
                Some(path) => remove(&path)?,
                None => {
                    let path = path.to_string_lossy();
                    return Ok(Some([&*path, " was left: it is elsewhere now"].concat()));
                }
            },
            _ => {}
        }
        Ok(None)
    }

    fn entry(&self, path: &Path, program: &str) -> Result<(), String> {
        let places = self.places;
        let ours = [
            places.icon(),
            places.menu_entry(),
            places.uninstall_entry(),
            places.shortcut(),
        ];
        let another =
            fs::read_to_string(path).is_ok_and(|text| desktop::of_another(&text, program));
        // Another installation shows the same names and icon now.
        let shared = *path == places.icon()
            && places
                .installed()
                .is_some_and(|folder| folder.join("editor").to_string_lossy() != program);
        if !ours.contains(&path.to_path_buf()) || another || shared {
            return Ok(());
        }
        remove(path)
    }

    fn settings(&mut self) -> Result<(), String> {
        let state = &self.places.state;
        (self.say)("Removing preferences, drafts and build results");
        if !self.places.state_named {
            return remove(state);
        }
        // A folder the user named may hold more than what Frameworks keeps.
        for name in STATE {
            remove(&state.join(name))?;
        }
        _ = fs::remove_dir(state);
        Ok(())
    }

    /// Remove the installation in `folder`. What was left, and why, is answered.
    pub(super) fn uninstall(&mut self, folder: &Path, keep: Keep) -> Result<Vec<String>, String> {
        let written = |error: io::Error| said(folder, &error);
        let mut receipt = Receipt::read(folder).map_err(written)?;
        let program = folder.join("editor");
        let mut left = Vec::new();
        // In the reverse order, so that the toolchain goes before rustup.
        let mut items = receipt.items().to_vec();
        items.reverse();
        let of_building =
            |item: &Item| matches!(item, Item::Toolchain | Item::Rustup | Item::Added(_));
        if !keep.added {
            for item in items.iter().filter(|item| of_building(item)) {
                left.extend(self.added(item, &receipt)?);
                receipt.forget(item).map_err(written)?;
            }
        }
        // While the command still says which installation is the shown one.
        for item in &items {
            if let Item::Entry(path) = item {
                self.entry(path, &program.to_string_lossy())?;
                receipt.forget(item).map_err(written)?;
            }
        }
        for item in &items {
            if let Item::Link(path) = item {
                let ours = *path == self.places.link()
                    && fs::read_link(path).is_ok_and(|target| target == program);
                if ours {
                    remove(path)?;
                }
                receipt.forget(item).map_err(written)?;
            }
        }
        if !keep.settings {
            self.settings()?;
        }
        (self.say)("Removing Frameworks");
        _ = fs::remove_dir_all(folder.join(".download"));
        for item in &items {
            let Item::File(path) = item else {
                continue;
            };
            // Keeping what was installed for building keeps its engine too.
            if keep.added && path.starts_with("godot/") {
                continue;
            }
            match inside(folder, path, false) {
                Ok(held) => {
                    gone(fs::remove_file(&held), &held)?;
                    prune(folder, &held);
                }
                Err(error) => left.push(said(&folder.join(path), &error)),
            }
            receipt.forget(item).map_err(written)?;
        }
        // What was kept stays listed, so that another installation here takes
        // it over and its uninstaller removes it.
        if receipt.items().is_empty() {
            receipt.discard().map_err(written)?;
        }
        if fs::remove_dir(folder).is_err() && folder.exists() {
            let folder = folder.to_string_lossy();
            left.push([&*folder, " was left: it still holds files"].concat());
        }
        Ok(left)
    }
}

/// Remove the folders that `file` leaves empty, up to `folder`.
fn prune(folder: &Path, file: &Path) {
    for held in file.ancestors().skip(1) {
        if held == folder || !held.starts_with(folder) || fs::remove_dir(held).is_err() {
            break;
        }
    }
}
