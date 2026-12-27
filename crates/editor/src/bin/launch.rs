//! What the Start menu runs: the editor without the console window Windows
//! gives a console program. The editor stays one, so that `editor compile`,
//! `export` and `api` answer in a terminal.

#![forbid(unsafe_code)]
#![windows_subsystem = "windows"]

use std::os::windows::process::CommandExt;
use std::process::{Command, ExitCode};

/// The editor gets a console that is never shown, which the tools it runs share.
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn main() -> ExitCode {
    let started = std::env::current_exe().and_then(|own| {
        Command::new(own.with_file_name("editor.exe"))
            .args(std::env::args_os().skip(1))
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
    });
    match started {
        Ok(_) => ExitCode::SUCCESS,
        Err(_) => ExitCode::FAILURE,
    }
}
