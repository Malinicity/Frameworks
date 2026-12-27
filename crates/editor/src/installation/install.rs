//! Putting Frameworks on the machine, and then what it lacks to build a game.
//! Running it again repairs or upgrades. Each thing is written to the receipt
//! before it is made.

use super::desktop;
use super::payload::{Entry, Payload};
use super::places::Places;
use super::plan::Plan;
use super::process::{self, CANCELLED, Download};
use super::receipt::{Item, Receipt};
use super::system::Need;
use super::{ENGINE_FILE, inside};
use std::fs;
use std::io;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

const GODOT: Download = Download {
    url: "https://github.com/godotengine/godot/releases/download/4.8-stable/Godot_v4.8-stable_linux.x86_64.zip",
    size: Some(66_987_858),
    hash: "df6cc1aa1dab73ae61bfe9607a4cbcd8e9d8312f1c2792bc7234c2c3bb3b8893",
};
const RUSTUP_INIT: Download = Download {
    url: "https://static.rust-lang.org/rustup/archive/1.29.4/x86_64-unknown-linux-gnu/rustup-init",
    size: None,
    hash: "dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13",
};
/// What rustup puts in Cargo's home.
const PROXIES: [&str; 18] = [
    "bin/cargo",
    "bin/cargo-clippy",
    "bin/cargo-fmt",
    "bin/cargo-miri",
    "bin/clippy-driver",
    "bin/rls",
    "bin/rust-analyzer",
    "bin/rust-gdb",
    "bin/rust-gdbgui",
    "bin/rust-lldb",
    "bin/rustc",
    "bin/rustdoc",
    "bin/rustfmt",
    "bin/rustup",
    "env",
    "env.fish",
    "env.nu",
    "env.tcsh",
];
const STAGING: &str = ".download";

/// What the user chose.
#[derive(Clone, Debug)]
pub(super) struct Choice {
    pub folder: PathBuf,
    pub shortcut: bool,
    /// Whether the licence terms of what is downloaded were accepted.
    pub downloads: bool,
}

/// Which of rustup's folders were there before anything ran.
#[derive(Clone, Copy, Debug)]
pub(super) struct Before {
    cargo_home: bool,
    rustup_home: bool,
}

impl Before {
    pub(super) fn of(places: &Places) -> Self {
        let there = |path: &Path| fs::symlink_metadata(path).is_ok();
        Self {
            cargo_home: there(&places.cargo_home),
            rustup_home: there(&places.rustup_home),
        }
    }
}

pub(super) struct Hands<'a> {
    pub places: &'a Places,
    pub before: Before,
    pub cancel: &'a AtomicBool,
    pub say: &'a mut dyn FnMut(&str),
}

fn said(path: &Path, error: &io::Error) -> String {
    [&path.to_string_lossy(), ": ", &error.to_string()].concat()
}

/// Whether Frameworks may be installed into `folder`: a folder of its own,
/// empty, new or one of its installations, so that nothing of another is ever
/// written over or later removed.
pub(super) fn admit(places: &Places, folder: &Path) -> Result<(), String> {
    let plain = folder.is_absolute()
        && folder
            .to_str()
            .is_some_and(|held| !held.chars().any(char::is_control))
        && !folder.components().any(|held| held == Component::ParentDir);
    if !plain {
        return Err(String::from("Name the folder by its full path"));
    }
    if places.home.starts_with(folder) {
        return Err(String::from("Choose a folder of its own for Frameworks"));
    }
    match fs::symlink_metadata(folder) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(said(folder, &error)),
        Ok(held) if !held.is_dir() => Err(String::from("That is a link or a file, not a folder")),
        Ok(_) => {
            let mut held = fs::read_dir(folder).map_err(|error| said(folder, &error))?;
            if held.next().is_none() || Receipt::is_in(folder) {
                Ok(())
            } else {
                Err(String::from(
                    "That folder holds other things. Choose an empty or new one",
                ))
            }
        }
    }
}

impl Hands<'_> {
    fn alive(&self) -> Result<(), String> {
        if self.cancel.load(Ordering::Acquire) {
            return Err(String::from(CANCELLED));
        }
        Ok(())
    }

    fn run(&mut self, command: Command) -> Result<(), String> {
        process::run(command, self.cancel, self.say, &mut || {})
    }

    fn place(
        &self,
        payload: &Payload,
        entry: &Entry,
        folder: &Path,
        receipt: &mut Receipt,
    ) -> Result<(), String> {
        let target = inside(folder, &entry.path, true).map_err(|error| said(folder, &error))?;
        let written = |error: io::Error| said(&target, &error);
        receipt
            .note(Item::File(entry.path.clone()))
            .map_err(written)?;
        let part = inside(folder, &[&entry.path, ".part"].concat(), true).map_err(written)?;
        match fs::remove_file(&part) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(written(error)),
            _ => {}
        }
        let mode = if entry.executable { 0o755 } else { 0o644 };
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(mode)
            .open(&part)
            .map_err(written)?;
        payload.copy(entry, &mut file).map_err(written)?;
        drop(file);
        fs::rename(part, &target).map_err(written)
    }

    /// The files of the package, checked against their sums, and what an older
    /// version had and this one does not is removed.
    fn files(
        &mut self,
        payload: &Payload,
        folder: &Path,
        receipt: &mut Receipt,
    ) -> Result<(), String> {
        (self.say)("Installing Frameworks");
        let stale: Vec<String> = receipt
            .items()
            .iter()
            .filter_map(|item| match item {
                Item::File(path) if !path.starts_with("godot/") => Some(path.clone()),
                _ => None,
            })
            .filter(|path| payload.entries().iter().all(|entry| &entry.path != path))
            .collect();
        for entry in payload.entries() {
            self.alive()?;
            self.place(payload, entry, folder, receipt)?;
        }
        for path in stale {
            let held = inside(folder, &path, false).map_err(|error| said(folder, &error))?;
            match fs::remove_file(&held) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    return Err(said(&held, &error));
                }
                _ => {}
            }
            receipt
                .forget(&Item::File(path))
                .map_err(|error| said(folder, &error))?;
        }
        let mut check = Command::new("sha256sum");
        check
            .args(["--check", "--strict", "--quiet", "SHA256SUMS.txt"])
            .current_dir(folder);
        self.run(check)
    }

    fn integrate(
        &mut self,
        payload: &Payload,
        choice: &Choice,
        receipt: &mut Receipt,
    ) -> Result<Vec<String>, String> {
        let folder = &choice.folder;
        let wanted = |name: &str| {
            payload
                .text(name)
                .ok_or_else(|| ["the installer lacks ", name].concat())
        };
        let (template, icon) = (wanted("frameworks.desktop")?, wanted("frameworks.svg")?);
        let failed = |error: io::Error| ["the menu entries: ", &error.to_string()].concat();
        let mut told = Vec::new();
        told.extend(desktop::link(self.places, folder, receipt).map_err(failed)?);
        let entries = desktop::entries(
            self.places,
            folder,
            &template,
            &icon,
            choice.shortcut,
            receipt,
        );
        told.extend(entries.map_err(failed)?);
        Ok(told)
    }

    fn godot(&mut self, folder: &Path, receipt: &mut Receipt) -> Result<(), String> {
        let staging = staged(folder)?;
        let archive = staging.join("godot.zip");
        process::fetch(&GODOT, &archive, self.cancel, self.say)?;
        let mut unzip = Command::new("unzip");
        unzip
            .args(["-q", "-o"])
            .arg(&archive)
            .arg("-d")
            .arg(&staging);
        self.run(unzip)?;
        let held = staging.join(ENGINE_FILE);
        if !fs::symlink_metadata(&held).is_ok_and(|held| held.is_file()) {
            return Err(String::from("The Godot download does not hold the engine"));
        }
        let relative = ["godot/", ENGINE_FILE].concat();
        let written = |error: io::Error| said(folder, &error);
        let target = inside(folder, &relative, true).map_err(written)?;
        fs::set_permissions(&held, fs::Permissions::from_mode(0o755)).map_err(written)?;
        receipt.note(Item::File(relative)).map_err(written)?;
        fs::rename(held, target).map_err(written)
    }

    /// Write down what rustup is about to add, then run it.
    fn rustup(&mut self, folder: &Path, receipt: &mut Receipt) -> Result<(), String> {
        let staging = staged(folder)?;
        let program = staging.join("rustup-init");
        process::fetch(&RUSTUP_INIT, &program, self.cancel, self.say)?;
        let written = |error: io::Error| said(folder, &error);
        fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).map_err(written)?;
        let places = self.places;
        self.note_homes(receipt).map_err(written)?;
        if !self.before.cargo_home && !self.before.rustup_home {
            receipt.note(Item::Rustup).map_err(written)?;
        } else if self.before.cargo_home {
            for proxy in PROXIES {
                let path = places.cargo_home.join(proxy);
                if fs::symlink_metadata(&path).is_err() {
                    receipt.note(Item::Added(path)).map_err(written)?;
                }
            }
        }
        (self.say)("Installing rustup");
        let mut command = Command::new(program);
        command
            .args(["-y", "--default-toolchain", "none", "--profile", "minimal"])
            .arg("--no-modify-path")
            // A Rust of the distribution is no reason to stop: it stays.
            .env("RUSTUP_INIT_SKIP_PATH_CHECK", "yes")
            .env("CARGO_HOME", &places.cargo_home)
            .env("RUSTUP_HOME", &places.rustup_home);
        self.run(command)
    }

    /// The folders of rustup that were not there are this installer's.
    fn note_homes(&self, receipt: &mut Receipt) -> io::Result<()> {
        if !self.before.cargo_home {
            receipt.note(Item::Added(self.places.cargo_home.clone()))?;
        }
        if !self.before.rustup_home {
            receipt.note(Item::Added(self.places.rustup_home.clone()))?;
        }
        Ok(())
    }

    /// The toolchain, what games are built from, and a first graph built and
    /// loaded, by the installed editor.
    fn prepare(&mut self, folder: &Path, receipt: &mut Receipt) -> Result<(), String> {
        let written = |error: io::Error| said(folder, &error);
        self.note_homes(receipt).map_err(written)?;
        if fs::symlink_metadata(self.places.toolchain_folder()).is_err() {
            receipt.note(Item::Toolchain).map_err(written)?;
        }
        (self.say)("Preparing Rust and building a first graph");
        let mut command = Command::new(folder.join("editor"));
        command.args(["requirements", "prepare"]);
        // The engine writes logs and caches while it tries the first graph.
        // They are no part of the installation: they go where the downloads
        // do, and leave with them.
        let scratch = folder.join(STAGING).join("engine");
        for home in ["XDG_DATA_HOME", "XDG_CACHE_HOME", "XDG_CONFIG_HOME"] {
            command.env(home, &scratch);
        }
        self.run(command)
    }

    /// Everything the plan says to download and install. A step that fails is
    /// told and the next ones that do not depend on it still run.
    fn requirements(
        &mut self,
        folder: &Path,
        plan: &Plan,
        receipt: &mut Receipt,
    ) -> Result<Vec<String>, String> {
        let mut told = Vec::new();
        let lacks = |need: Need| plan.system.contains(&need);
        let mut step = |done: Result<(), String>, what: &str| match done {
            Err(why) if why == CANCELLED => Err(why),
            Err(why) => {
                told.push([what, " did not finish: ", &why].concat());
                Ok(false)
            }
            Ok(()) => Ok(true),
        };
        if plan.godot {
            let done = if lacks(Need::Curl) || lacks(Need::Unzip) {
                Err(String::from("curl and unzip are needed"))
            } else {
                self.godot(folder, receipt)
            };
            step(done, "Installing Godot")?;
        }
        let mut rustup = true;
        if plan.rustup {
            self.alive()?;
            let done = if lacks(Need::Curl) {
                Err(String::from("curl is needed"))
            } else {
                self.rustup(folder, receipt)
            };
            rustup = step(done, "Installing rustup")?;
        }
        if rustup {
            self.alive()?;
            let done = self.prepare(folder, receipt);
            step(done, "Preparing Rust and building a first graph")?;
        }
        Ok(told)
    }

    /// Install the `payload` as chosen. What stays undone is answered.
    pub(super) fn install(
        &mut self,
        payload: &Payload,
        choice: &Choice,
        plan: &Plan,
    ) -> Result<Vec<String>, String> {
        let folder = &choice.folder;
        admit(self.places, folder)?;
        fs::create_dir_all(folder).map_err(|error| said(folder, &error))?;
        let mut receipt = Receipt::read(folder).map_err(|error| said(folder, &error))?;
        self.files(payload, folder, &mut receipt)?;
        let mut told = self.integrate(payload, choice, &mut receipt)?;
        if plan.installs() {
            if choice.downloads {
                let done = self.requirements(folder, plan, &mut receipt);
                _ = fs::remove_dir_all(folder.join(STAGING));
                told.extend(done?);
            } else {
                told.push(String::from(
                    "Nothing was downloaded: building a game needs what is missing",
                ));
            }
        }
        if !plan.system.is_empty() {
            let command = plan
                .command()
                .map_or_else(String::new, |command| [" · ", &command].concat());
            told.push(["System packages are still missing", &command].concat());
        }
        Ok(told)
    }
}

/// The folder downloads are kept in while they are installed.
fn staged(folder: &Path) -> Result<PathBuf, String> {
    let staging = folder.join(STAGING);
    _ = fs::remove_dir_all(&staging);
    fs::create_dir(&staging).map_err(|error| said(&staging, &error))?;
    Ok(staging)
}
