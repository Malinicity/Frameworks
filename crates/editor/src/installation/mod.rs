//! The installer and the uninstaller of Frameworks. The installer is one file,
//! the editor with the rest of the package after it (`cargo xtask installer`),
//! and `editor uninstall` removes what it put there.

mod chrome;
mod desktop;
mod install;
mod payload;
mod places;
mod plan;
mod process;
mod receipt;
mod removal;
mod system;
#[cfg(test)]
mod tests;
mod uninstall;
mod window;

use payload::Payload;
use places::Places;
use std::ffi::OsString;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

/// The engine the installer puts in the `godot` folder beside the editor.
pub(crate) const ENGINE_FILE: &str = "Godot_v4.8-stable_linux.x86_64";

const SETUP_USAGE: &str = "FrameworksSetup [--into DIR] [--desktop-shortcut]
FrameworksSetup --silent [--accept-licenses] [--into DIR] [--desktop-shortcut]
";
const REMOVAL_USAGE: &str =
    "frameworks-editor uninstall [--silent [--keep-settings] [--keep-requirements]]
";
/// Done, with something left that the user was told.
const LEFT: u8 = 3;

/// Where `relative` is below `folder`, reached through no link. With `create`
/// the folders on the way are made.
fn inside(folder: &Path, relative: &str, create: bool) -> io::Result<PathBuf> {
    if !payload::contained(relative) {
        return Err(io::Error::other("a path that leaves its folder"));
    }
    let mut held = folder.to_path_buf();
    let mut parts = relative.split('/').peekable();
    while let Some(part) = parts.next() {
        held.push(part);
        if parts.peek().is_none() {
            break;
        }
        match fs::symlink_metadata(&held) {
            Ok(found) if found.is_dir() => {}
            Ok(_) => return Err(io::Error::other("a link or a file is where a folder goes")),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                if create {
                    fs::create_dir(&held)?;
                }
            }
            Err(error) => return Err(error),
        }
    }
    Ok(held)
}

/// Whether the running program is an installer file.
pub(crate) fn carried() -> bool {
    let program = std::env::current_exe();
    program.is_ok_and(|program| matches!(Payload::open(&program), Ok(Some(_))))
}

fn told(line: &str) {
    // Nothing reads a closed terminal; the work goes on.
    _ = io::stdout().write_all([line, "\n"].concat().as_bytes());
}

fn failed(why: &str) -> ExitCode {
    _ = io::stderr().write_all([why, "\n"].concat().as_bytes());
    ExitCode::FAILURE
}

fn usage(text: &str) -> ExitCode {
    _ = io::stderr().write_all(text.as_bytes());
    ExitCode::from(2)
}

fn finished(left: Result<Vec<String>, String>) -> ExitCode {
    match left {
        Ok(left) if left.is_empty() => ExitCode::SUCCESS,
        Ok(left) => {
            left.iter().for_each(|line| told(line));
            ExitCode::from(LEFT)
        }
        Err(why) => failed(&why),
    }
}

#[derive(Debug, Default, Eq, PartialEq)]
struct SetupWords {
    silent: bool,
    accepted: bool,
    shortcut: bool,
    into: Option<PathBuf>,
}

impl SetupWords {
    fn read(words: &[OsString]) -> Option<Self> {
        let mut held = Self::default();
        let mut words = words.iter();
        while let Some(word) = words.next() {
            match word.to_str()? {
                "--silent" => held.silent = true,
                "--accept-licenses" => held.accepted = true,
                "--desktop-shortcut" => held.shortcut = true,
                "--into" => held.into = Some(PathBuf::from(words.next()?)),
                _ => return None,
            }
        }
        // Without a window nobody can accept, so the words must.
        (held.silent || !held.accepted).then_some(held)
    }
}

/// Run the installer this file is.
pub(crate) fn setup(words: Vec<OsString>) -> ExitCode {
    let Some(words) = SetupWords::read(&words) else {
        return usage(SETUP_USAGE);
    };
    let opened = std::env::current_exe()
        .map_err(|error| error.to_string())
        .and_then(|program| {
            let payload = Payload::open(&program).map_err(|error| error.to_string())?;
            let payload = payload.ok_or("this file carries nothing to install")?;
            let places = Places::of_user()?;
            // Before anything is asked of the machine, which may make folders.
            let before = install::Before::of(&places);
            let folder = match words.into.clone().or_else(|| places.installed()) {
                Some(folder) => folder,
                None => places.default_folder(),
            };
            Ok(window::Opened {
                places,
                before,
                payload: Arc::new(payload),
                program,
                folder,
            })
        });
    let opened = match opened {
        Ok(opened) => opened,
        Err(why) => return failed(&why),
    };
    if !words.silent {
        return match window::run(opened) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => failed(&error.to_string()),
        };
    }
    let folder = opened.folder;
    if let Err(why) = install::admit(&opened.places, &folder) {
        return failed(&why);
    }
    let report = plan::report(&opened.program, &folder);
    let plan = plan::Plan::of(report.as_deref(), &opened.places, Path::new("/"));
    told(&plan.describe());
    let choice = install::Choice {
        folder,
        shortcut: words.shortcut,
        downloads: words.accepted,
    };
    let cancel = AtomicBool::new(false);
    let mut say = told;
    let mut hands = install::Hands {
        places: &opened.places,
        before: opened.before,
        cancel: &cancel,
        say: &mut say,
    };
    finished(hands.install(&opened.payload, &choice, &plan))
}

/// Remove the installation this program belongs to.
pub(crate) fn uninstall(words: Vec<OsString>) -> ExitCode {
    let mut silent = false;
    let mut keep = uninstall::Keep::default();
    for word in &words {
        match word.to_str() {
            Some("--silent") => silent = true,
            Some("--keep-settings") => keep.settings = true,
            Some("--keep-requirements") => keep.added = true,
            _ => return usage(REMOVAL_USAGE),
        }
    }
    if !silent && keep != uninstall::Keep::default() {
        return usage(REMOVAL_USAGE);
    }
    let found = std::env::current_exe()
        .map_err(|error| error.to_string())
        .and_then(|program| {
            let folder = uninstall::installed(&program)?;
            let places = Places::of_user()?;
            let added = uninstall::added(&places, &folder)?;
            Ok(removal::Opened {
                places,
                folder,
                added,
            })
        });
    let opened = match found {
        Ok(opened) => opened,
        Err(why) => return failed(&why),
    };
    if !silent {
        return match removal::run(opened) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) => failed(&error.to_string()),
        };
    }
    let cancel = AtomicBool::new(false);
    let mut say = told;
    let mut removal = uninstall::Removal {
        places: &opened.places,
        cancel: &cancel,
        say: &mut say,
    };
    finished(removal.uninstall(&opened.folder, keep))
}
