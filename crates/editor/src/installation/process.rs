//! Running the programs of an installation: their lines are told as they come,
//! and a cancellation ends them with everything they started.

use std::fs;
use std::io::{self, BufRead, BufReader};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;

pub(super) const CANCELLED: &str = "Cancelled";

/// The processes that `root` started, and theirs: the tools of a build are each
/// the leader of a group of their own, so a signal to one group misses them.
fn tree(root: u32) -> Vec<u32> {
    let parents: Vec<(u32, u32)> = fs::read_dir("/proc")
        .into_iter()
        .flatten()
        .filter_map(|held| {
            let id: u32 = held.ok()?.file_name().to_str()?.parse().ok()?;
            let stat = fs::read_to_string(["/proc/", &id.to_string(), "/stat"].concat()).ok()?;
            // The name, in parentheses, may hold anything; the parent is the
            // second word after it.
            let after = stat.rsplit_once(") ")?.1;
            let parent = after.split(' ').nth(1)?.parse().ok()?;
            Some((id, parent))
        })
        .collect();
    let mut found = Vec::from([root]);
    let mut at = 0;
    while let Some(&parent) = found.get(at) {
        let children = parents.iter().filter(|held| held.1 == parent);
        found.extend(children.map(|held| held.0));
        at += 1;
    }
    found
}

fn end(root: u32) {
    let ids = tree(root).into_iter().map(|id| id.to_string());
    _ = Command::new("kill")
        .args(["-s", "KILL", "--"])
        .args(ids)
        .stderr(Stdio::null())
        .status();
}

/// Run `command` to its end, telling `line` each line of either of its streams
/// and calling `tick` while it works. A failure answers its last lines.
pub(super) fn run(
    mut command: Command,
    cancel: &AtomicBool,
    line: &mut dyn FnMut(&str),
    tick: &mut dyn FnMut(),
) -> Result<(), String> {
    let program = command.get_program().to_string_lossy().into_owned();
    let cannot = |error: io::Error| [&program, ": ", &error.to_string()].concat();
    let (reader, writer) = io::pipe().map_err(cannot)?;
    command
        .stdin(Stdio::null())
        .stdout(writer.try_clone().map_err(cannot)?)
        .stderr(writer);
    let mut child = command.spawn().map_err(cannot)?;
    // It holds the ends that are written to, which would keep the pipe open.
    drop(command);
    let (told, heard) = mpsc::channel();
    let spawned = std::thread::Builder::new()
        .name(String::from("installer output"))
        .spawn(move || {
            for held in BufReader::new(reader).split(b'\n') {
                let Ok(held) = held else { break };
                let text = String::from_utf8_lossy(&held).trim_end().to_owned();
                if told.send(text).is_err() {
                    break;
                }
            }
        });
    if let Err(error) = spawned {
        end(child.id());
        _ = child.wait();
        return Err(cannot(error));
    }
    let mut last: Vec<String> = Vec::new();
    let status = loop {
        if cancel.load(Ordering::Acquire) {
            end(child.id());
            _ = child.wait();
            return Err(String::from(CANCELLED));
        }
        match heard.recv_timeout(Duration::from_millis(100)) {
            Ok(text) => {
                line(&text);
                if !text.is_empty() {
                    last.push(text);
                    let extra = last.len().saturating_sub(8);
                    last.drain(..extra);
                }
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {
                tick();
                if let Some(status) = child.try_wait().map_err(cannot)? {
                    break status;
                }
            }
            Err(RecvTimeoutError::Disconnected) => break child.wait().map_err(cannot)?,
        }
    };
    if status.success() {
        return Ok(());
    }
    let said = last.join("\n");
    Err([
        &program,
        " did not finish (",
        &status.to_string(),
        ")\n",
        &said,
    ]
    .concat())
}

/// Whether the file at `path` is the published one.
pub(super) fn verify(path: &Path, size: Option<u64>, hash: &str) -> Result<(), String> {
    let name = path.to_string_lossy();
    let held = fs::metadata(path).map_err(|error| [&*name, ": ", &error.to_string()].concat())?;
    if size.is_some_and(|size| size != held.len()) {
        return Err([&*name, " is not as long as the published file"].concat());
    }
    let told = Command::new("sha256sum").arg("--").arg(path).output();
    let told = told.map_err(|error| ["sha256sum: ", &error.to_string()].concat())?;
    let text = String::from_utf8_lossy(&told.stdout);
    let found = text.split_whitespace().next();
    // A name with a backslash is told with one before the hash.
    let found = found.map(|held| held.trim_start_matches('\\'));
    if !told.status.success() || found != Some(hash) {
        return Err([&*name, " does not have the published hash"].concat());
    }
    Ok(())
}

/// One file from its maker.
#[derive(Debug)]
pub(super) struct Download {
    pub url: &'static str,
    pub size: Option<u64>,
    pub hash: &'static str,
}

/// Get `wanted` into `to` and take it only when it is the published file.
pub(super) fn fetch(
    wanted: &Download,
    to: &Path,
    cancel: &AtomicBool,
    say: &mut dyn FnMut(&str),
) -> Result<(), String> {
    say(&["Downloading ", wanted.url].concat());
    let mut command = Command::new("curl");
    command
        .args(["--fail", "--location", "--silent", "--show-error"])
        .args(["--proto", "=https", "--tlsv1.2", "--output"])
        .arg(to)
        .arg(wanted.url);
    let mut shown = 0;
    // What curl says of a failure is in the last lines that `run` answers.
    run(command, cancel, &mut |_| {}, &mut || {
        let held = fs::metadata(to).map_or(0, |held| held.len());
        let part = wanted.size.map_or(0, |size| held * 10 / size.max(1));
        if part > shown {
            shown = part;
            say(&[&(part * 10).to_string(), " %"].concat());
        }
    })?;
    verify(to, wanted.size, wanted.hash)
}
