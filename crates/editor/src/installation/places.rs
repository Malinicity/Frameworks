//! Where the user keeps what the installer touches. Each folder is read once,
//! and tests give their own.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

pub(super) const TOOLCHAIN: &str = "1.100.1-x86_64-unknown-linux-gnu";

#[derive(Clone, Debug)]
pub(super) struct Places {
    pub home: PathBuf,
    /// The user's data, `XDG_DATA_HOME`.
    pub data: PathBuf,
    /// The folder of the preferences, drafts and build results of Frameworks.
    pub state: PathBuf,
    /// Whether the user named that folder, so that it may hold other things.
    pub state_named: bool,
    pub desktop: PathBuf,
    pub cargo_home: PathBuf,
    pub rustup_home: PathBuf,
    /// The folders of the search path.
    pub search: Vec<PathBuf>,
}

fn absolute(held: Option<OsString>) -> Option<PathBuf> {
    held.map(PathBuf::from).filter(|path| path.is_absolute())
}

fn variable(name: &str) -> Option<PathBuf> {
    absolute(std::env::var_os(name))
}

/// The folder the variable `name` names, else the `usual` one.
fn folder(name: &str, usual: PathBuf) -> PathBuf {
    match variable(name) {
        Some(folder) => folder,
        None => usual,
    }
}

/// The folder the desktop shows, as the desktop itself names it.
fn desktop(home: &Path) -> PathBuf {
    let told = Command::new("xdg-user-dir").arg("DESKTOP").output().ok();
    let told = told.filter(|told| told.status.success());
    let told = told.and_then(|told| String::from_utf8(told.stdout).ok());
    let told = told.map(|told| PathBuf::from(told.trim()));
    // The home folder itself is what it answers when there is none.
    match told.filter(|held| held.is_absolute() && held != home) {
        Some(folder) => folder,
        None => home.join("Desktop"),
    }
}

impl Places {
    pub(super) fn of_user() -> Result<Self, String> {
        let home = variable("HOME").ok_or("HOME does not name a folder")?;
        let recovery = crate::storage::draft::directory();
        let state = recovery.and_then(|held| held.parent().map(Path::to_path_buf));
        let search = std::env::var_os("PATH")
            .iter()
            .flat_map(std::env::split_paths)
            .filter(|held| held.is_absolute())
            .collect();
        Ok(Self {
            data: folder("XDG_DATA_HOME", home.join(".local/share")),
            state: state.ok_or("there is no folder for the state of Frameworks")?,
            state_named: std::env::var_os("FRAMEWORKS_STATE").is_some(),
            desktop: desktop(&home),
            cargo_home: folder("CARGO_HOME", home.join(".cargo")),
            rustup_home: folder("RUSTUP_HOME", home.join(".rustup")),
            search,
            home,
        })
    }

    /// A user of its own under `root`.
    #[cfg(test)]
    pub(super) fn under(root: &Path) -> Self {
        let home = root.join("home");
        Self {
            data: home.join(".local/share"),
            state: home.join(".local/state/frameworks"),
            state_named: false,
            desktop: home.join("Desktop"),
            cargo_home: home.join(".cargo"),
            rustup_home: home.join(".rustup"),
            search: Vec::from([root.join("usr/bin")]),
            home,
        }
    }

    /// Where Frameworks is installed when the user names no other folder.
    pub(super) fn default_folder(&self) -> PathBuf {
        self.home.join(".local/opt/frameworks")
    }

    /// The command that starts the editor from a terminal.
    pub(super) fn link(&self) -> PathBuf {
        self.home.join(".local/bin/frameworks-editor")
    }

    pub(super) fn menu_entry(&self) -> PathBuf {
        self.data.join("applications/frameworks.desktop")
    }

    pub(super) fn uninstall_entry(&self) -> PathBuf {
        self.data.join("applications/frameworks-uninstall.desktop")
    }

    pub(super) fn icon(&self) -> PathBuf {
        self.data.join("icons/hicolor/scalable/apps/frameworks.svg")
    }

    pub(super) fn shortcut(&self) -> PathBuf {
        self.desktop.join("frameworks.desktop")
    }

    pub(super) fn toolchain_folder(&self) -> PathBuf {
        self.rustup_home.join("toolchains").join(TOOLCHAIN)
    }

    pub(super) fn found(&self, program: &str) -> Option<PathBuf> {
        let mut held = self.search.iter().map(|folder| folder.join(program));
        held.find(|held| held.is_file())
    }

    /// rustup where it installs itself, else on the search path, as a check of
    /// the builder looks for it.
    pub(super) fn rustup(&self) -> Option<PathBuf> {
        let homes = [self.cargo_home.clone(), self.home.join(".cargo")];
        let mut held = homes.into_iter().map(|home| home.join("bin/rustup"));
        held.find(|held| held.is_file())
            .or_else(|| self.found("rustup"))
    }

    /// The installation the command of a terminal starts, if it starts one.
    pub(super) fn installed(&self) -> Option<PathBuf> {
        let program = std::fs::read_link(self.link()).ok()?;
        let folder = program.parent()?;
        super::receipt::Receipt::is_in(folder).then(|| folder.to_path_buf())
    }
}
