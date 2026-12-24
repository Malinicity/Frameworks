//! Everything besides the generated files that decides what Cargo builds.
//!
//! The same source built by another compiler, linker or kit, against another
//! engine or with other options is another library, so it is another
//! generation. What is validated here is also what the Cargo command is made
//! from, so the two cannot drift apart.

mod check;
mod config;
mod disk;
mod findings;
mod msvc;
mod setup;
#[cfg(test)]
mod tests;
mod toolchain;
mod tools;

pub(crate) use check::missing_template;
pub use check::{CheckReport, Purpose, check};
pub(crate) use findings::Refusal;
pub use findings::{Component, Finding, FindingKind};
pub use setup::{Step, prove, set_up};
pub use tools::{ignored_variables, tools_in_use};

use crate::manifest::hex;
use crate::portable;
use crate::run::{Failure, capture};
use crate::store::Profile;
use compiler::Fnv;
use config::{cargo_home, options};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tools::Tools;

/// The variable the engine bindings read to find the executable.
pub(crate) const ENGINE: &str = "GDRUST_GODOT_BIN";
/// The toolchain the project pins, also used outside the workspace.
pub(crate) const TOOLCHAIN: &str = "1.100.1";
pub(crate) const TARGET: &str = "x86_64-pc-windows-msvc";
/// How long a tool may take to answer a question.
const PATIENCE: Duration = Duration::from_secs(60);
/// How long the link of an empty program may take.
const LINKING: Duration = Duration::from_secs(120);
/// The variable that names the linker of the one target.
const LINKER: &str = "CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER";

/// The engine executable a build and its proof are made against.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Engine {
    pub path: PathBuf,
    pub sum: u64,
    pub version: String,
}

/// A digest of a large file, eight bytes at a time.
fn digest(path: &Path) -> io::Result<u64> {
    let mut file = File::open(path)?;
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    let mut chunk = vec![0u8; 1 << 20];
    let mut length = 0u64;
    loop {
        let read = file.read(&mut chunk)?;
        let Some(bytes) = chunk.get(..read).filter(|bytes| !bytes.is_empty()) else {
            return Ok(hash ^ length);
        };
        length += read as u64;
        let (words, rest) = bytes.as_chunks::<8>();
        for word in words {
            hash = (hash ^ u64::from_le_bytes(*word)).wrapping_mul(0x0100_0000_01b3);
        }
        for byte in rest {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
}

/// The engine executable to use: the chosen one, else the environment's.
pub(crate) fn engine_path(chosen: Option<&Path>) -> io::Result<PathBuf> {
    let path = chosen
        .map(Path::to_path_buf)
        .or_else(|| std::env::var_os(ENGINE).map(PathBuf::from))
        .ok_or_else(|| io::Error::other("no engine executable is configured"))?;
    fs::canonicalize(path)
}

/// Whether `version` is a stable engine 4.8, compared part by part: `4.8.stable`
/// or a patch of it such as `4.8.1.stable`.
pub(crate) fn supported(version: &str) -> bool {
    let mut parts = version.trim().split('.');
    if parts.next() != Some("4") || parts.next() != Some("8") {
        return false;
    }
    match parts.next() {
        Some("stable") => true,
        Some(patch) => patch.parse::<u32>().is_ok() && parts.next() == Some("stable"),
        None => false,
    }
}

fn godot(kind: FindingKind, detail: String) -> Refusal {
    Finding::new(Component::Godot, kind, detail).into()
}

impl Engine {
    pub fn capture(chosen: Option<&Path>, cancel: &AtomicBool) -> Result<Self, Refusal> {
        let path =
            engine_path(chosen).map_err(|error| godot(FindingKind::Missing, error.to_string()))?;
        let mut command = Command::new(&path);
        command.arg("--version");
        let answer = match capture(command, cancel, PATIENCE) {
            Ok(answer) => answer,
            Err(Failure::Cancelled) => return Err(Failure::Cancelled.into()),
            Err(Failure::Process(error)) => {
                return Err(godot(FindingKind::Unusable, error.to_string()));
            }
        };
        let version = answer.stdout.trim().to_string();
        if !answer.success || !supported(&version) {
            let why = [
                "a Godot 4.8 stable editor is required, this executable says ",
                &version,
            ]
            .concat();
            return Err(godot(FindingKind::Incompatible, why));
        }
        let sum = digest(&path)?;
        Ok(Self { path, sum, version })
    }

    /// The engine as an engine program and a manifest write it.
    pub fn text(&self) -> String {
        hex(self.sum)
    }
}

/// The system folder that holds the shell and PowerShell.
fn system() -> io::Result<PathBuf> {
    std::env::var_os("SystemRoot")
        .map(|root| PathBuf::from(root).join("System32"))
        .ok_or_else(|| io::Error::other("there is no system folder"))
}

/// Leave out of `command` every inherited variable that would put another
/// program in the place of a validated one.
fn disown(command: &mut Command) {
    for (name, _) in std::env::vars_os() {
        if config::conflicting(&name.to_string_lossy().to_ascii_uppercase()) {
            command.env_remove(&name);
        }
    }
}

/// The end of what a tool wrote, enough to say why it failed.
pub(crate) fn last_words(text: &str) -> &str {
    let from = text.ceil_char_boundary(text.len().saturating_sub(4096));
    text.split_at_checked(from).map_or(text, |(_, tail)| tail)
}

/// A folder of its own under `scratch`, removed with what it holds.
pub(crate) struct Private(PathBuf);

impl Private {
    pub(crate) fn new(scratch: &Path) -> io::Result<Self> {
        let since = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(io::Error::other)?;
        let name = [
            "environment-",
            &std::process::id().to_string(),
            "-",
            &since.as_nanos().to_string(),
        ]
        .concat();
        let dir = scratch.join(name);
        fs::create_dir_all(&dir)?;
        Ok(Self(dir))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Private {
    fn drop(&mut self) {
        // Only its own folder; what a running program still holds stays.
        drop(fs::remove_dir_all(&self.0));
    }
}

/// The folders of this machine that a library given away must not name, each
/// with what is written in its place; a later one is inside an earlier one.
pub(crate) fn machine_folders() -> Vec<(PathBuf, &'static str)> {
    let user = std::env::var_os("USERPROFILE").map(PathBuf::from);
    [(user, "home"), (cargo_home(), "cargo")]
        .into_iter()
        .filter_map(|(folder, name)| folder.map(|folder| (folder, name)))
        .collect()
}

/// The compiler flags of a Release library that writes `folders` short.
fn release_flags(folders: &[(PathBuf, &str)]) -> String {
    let folders: Vec<(&Path, &str)> = folders
        .iter()
        .map(|(folder, name)| (folder.as_path(), *name))
        .collect();
    portable::flags(&folders)
}

/// What one build runs with.
pub(crate) struct BuildEnvironment {
    pub engine: Engine,
    tools: Tools,
    dir: PathBuf,
    release: String,
    /// The text of the tools, the engine and the options.
    pub text: String,
}

impl BuildEnvironment {
    /// The validated environment for a build of the crate in `dir`, using
    /// `scratch` for what validating it writes.
    pub fn capture(
        dir: &Path,
        scratch: &Path,
        engine: Option<&Path>,
        cancel: &AtomicBool,
    ) -> Result<Self, Refusal> {
        let engine = Engine::capture(engine, cancel)?;
        let tools = Tools::current(scratch, cancel)?;
        let held = options(dir, &tools.msvc)?;
        let mut folders = machine_folders();
        // The flags decide the library as much as the options of the machine
        // do; a Debug one takes a part of them. Where the build is kept is
        // left out of the identity: it is written short, and two stores of
        // the same sources must still give the same.
        let mut flags = Fnv::new();
        flags.blob(release_flags(&folders).as_bytes());
        folders.push((scratch.to_path_buf(), "frameworks"));
        let release = release_flags(&folders);
        let text = [
            &tools.text,
            "engine ",
            &engine.text(),
            "\nflags ",
            &hex(flags.finish()),
            "\noptions ",
            &hex(held),
            "\n",
        ]
        .concat();
        Ok(Self {
            engine,
            tools,
            dir: dir.to_path_buf(),
            release,
            text,
        })
    }

    /// Cargo as this environment builds `profile`, writing its output under
    /// `target`. Both profiles link the C runtime in; only Release hides the
    /// paths, which the debugger reads in a Debug one.
    pub fn command(&self, target: &Path, profile: Profile, arguments: &[&str]) -> Command {
        let flags = match profile {
            Profile::Debug => portable::STATIC_RUNTIME,
            Profile::Release => &self.release,
        };
        let mut command = self.tools.cargo(&self.dir, arguments);
        command
            .env("CARGO_ENCODED_RUSTFLAGS", flags)
            .env(ENGINE, &self.engine.path)
            .env(LINKER, &self.tools.msvc.linker)
            .env("CARGO_TARGET_DIR", target)
            // Intermediates too: a build directory shared between stores by
            // the user's own configuration would mix their programs.
            .env("CARGO_BUILD_BUILD_DIR", target)
            .env("CARGO_TERM_COLOR", "never");
        command
    }

    /// Whether the engine, the tools and the options are still what was
    /// captured.
    pub fn unchanged(&self) -> bool {
        let options = options(&self.dir, &self.tools.msvc).is_ok_and(|held| {
            self.text
                .ends_with(&["\noptions ", &hex(held), "\n"].concat())
        });
        options
            && digest(&self.engine.path).is_ok_and(|sum| sum == self.engine.sum)
            && self.tools.unchanged()
    }
}
