//! The official pages the editor sends its user to, opened by the desktop.

use iced::Task;
use std::ffi::OsStr;
use std::process::{Command, Stdio};

/// What the desktop provides to open an address in the user's browser.
const OPENER: &str = "xdg-open";

/// An official page where the user installs what the editor cannot.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Page {
    Rustup,
    Godot,
    RustLicense,
    Source,
}

impl Page {
    pub(in crate::studio) const fn url(self) -> &'static str {
        match self {
            Self::Rustup => "https://rustup.rs/",
            Self::Godot => "https://godotengine.org/download/linux/",
            Self::RustLicense => "https://www.rust-lang.org/policies/licenses",
            Self::Source => "https://github.com/Malinicity/Frameworks",
        }
    }
}

/// Ask the desktop to open `page`.
pub(super) fn open(page: Page) -> std::io::Result<Task<bool>> {
    open_outside(page.url())
}

/// Hand an address or a file to what the desktop opens it with. The task answers
/// whether it did; an error means the opener could not be started.
pub(in crate::studio) fn open_outside(target: impl AsRef<OsStr>) -> std::io::Result<Task<bool>> {
    let mut child = Command::new(OPENER)
        .arg(target)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    let (told, heard) = iced::futures::channel::oneshot::channel();
    // The opener may stay as long as what it started: nothing here waits for it.
    std::thread::Builder::new()
        .name(String::from("page opener"))
        .spawn(move || {
            let opened = child.wait().is_ok_and(|status| status.success());
            // Nobody listens once the editor is closing.
            _ = told.send(opened);
        })?;
    Ok(Task::future(async {
        heard.await.is_ok_and(|opened| opened)
    }))
}
