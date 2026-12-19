//! Packaging a project with the engine's own exporter.
//!
//! It needs the official export templates of the engine version, under
//! `target/templates` or where `FRAMEWORKS_AOT_TEMPLATES` says. Without them
//! it fails: an export that was not made is not an export that passed.

use crate::engine::repository;
use crate::support::Made;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const PRESETS: &str = include_str!("export_presets.cfg");
const VERSION: &str = "4.8.stable";

pub fn godot() -> Made<PathBuf> {
    let configured = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    Ok(PathBuf::from(configured))
}

pub fn presented(path: &Path) -> String {
    let text = path.to_string_lossy().into_owned();
    let text = text
        .strip_prefix(r"\\?\")
        .map_or(text.as_str(), |held| held);
    text.replace('\\', "/")
}

/// The preset of the evidence with the templates of this machine.
pub fn presets(templates: &Path) -> Made<String> {
    let mut text = String::new();
    let mut replaced = [0, 0];
    for line in PRESETS.lines() {
        let chosen = ["debug", "release"]
            .into_iter()
            .enumerate()
            .find(|(_, kind)| line.starts_with(&["custom_template/", kind, "="].concat()));
        match chosen {
            Some((at, kind)) => {
                let file = templates.join(["windows_", kind, "_x86_64.exe"].concat());
                if !file.is_file() {
                    return Err(["no export template ", &presented(&file)].concat().into());
                }
                text.extend(["custom_template/", kind, "=\"", &presented(&file), "\"\n"]);
                if let Some(count) = replaced.get_mut(at) {
                    *count += 1;
                }
            }
            None => text.extend([line, "\n"]),
        }
    }
    if replaced != [1, 1] {
        return Err("the preset does not name each template once".into());
    }
    Ok(text)
}

pub fn templates() -> Made<PathBuf> {
    let held = std::env::var_os("FRAMEWORKS_AOT_TEMPLATES")
        .map_or_else(|| repository().join("target/templates"), PathBuf::from);
    let version = fs::read_to_string(held.join("version.txt")).map_err(|_| {
        "no export templates: put the official ones under target/templates or set FRAMEWORKS_AOT_TEMPLATES"
    })?;
    if version.trim() != VERSION {
        return Err("the export templates are of another engine version".into());
    }
    Ok(held)
}

/// Run a program to its end within `limit`, everything it prints into `log`.
pub fn run(command: &mut Command, log: &Path, limit: Duration) -> Made<Duration> {
    let sink = fs::File::create(log)?;
    let started = Instant::now();
    let mut child = command
        .stdin(Stdio::null())
        .stdout(sink.try_clone()?)
        .stderr(sink)
        .spawn()?;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if started.elapsed() > limit {
            child.kill()?;
            child.wait()?;
            return Err(["no end in time, see ", &presented(log)].concat().into());
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    if !status.success() {
        let text = fs::read_to_string(log)?;
        return Err([&status.to_string(), "\n", &text].concat().into());
    }
    Ok(started.elapsed())
}
