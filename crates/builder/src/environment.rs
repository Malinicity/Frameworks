//! Everything besides the generated files that decides what Cargo builds.
//!
//! The same source built by another compiler, against another engine or with
//! other options is another library, so it is another generation. What is
//! captured here is also what the Cargo command is made from, so the two
//! cannot drift apart.

use crate::manifest::hex;
use crate::run::{Failure, capture};
use compiler::Fnv;
use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// The variable the engine bindings read to find the executable.
pub(crate) const ENGINE: &str = "GDRUST_GODOT_BIN";
/// The toolchain the project pins, also used outside the workspace.
pub(crate) const TOOLCHAIN: &str = "1.100.1";
pub(crate) const TARGET: &str = "x86_64-pc-windows-msvc";
/// How long a tool may take to say which version it is.
const PATIENCE: Duration = Duration::from_secs(60);

/// The engine executable a build and its proof are made against.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Engine {
    pub path: PathBuf,
    pub sum: u64,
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

/// Whether `version` is engine 4.8, compared part by part.
fn supported(version: &str) -> bool {
    let mut parts = version.trim().split('.');
    parts.next() == Some("4") && parts.next() == Some("8")
}

fn said(command: Command, cancel: &AtomicBool) -> Result<String, Failure> {
    let answer = capture(command, cancel, PATIENCE)?;
    if !answer.success {
        return Err(io::Error::other("a tool that reports its version failed").into());
    }
    Ok(answer.stdout)
}

impl Engine {
    pub fn capture(chosen: Option<&Path>, cancel: &AtomicBool) -> Result<Self, Failure> {
        let path = engine_path(chosen)?;
        let mut command = Command::new(&path);
        command.arg("--version");
        let version = said(command, cancel)?;
        if !supported(&version) {
            let why = ["Godot 4.8 is required, this engine is ", version.trim()].concat();
            return Err(io::Error::other(why).into());
        }
        let sum = digest(&path)?;
        Ok(Self { path, sum })
    }

    /// The engine as an engine program and a manifest write it.
    pub fn text(&self) -> String {
        hex(self.sum)
    }
}

/// The build options Cargo and its tools read from the environment, by the
/// name Windows compares them by. `CARGO_TARGET_DIR` only says where to put
/// the output.
fn counts(name: &str) -> bool {
    if name == "CARGO_TARGET_DIR" {
        return false;
    }
    matches!(
        name,
        "RUSTFLAGS"
            | "CARGO_ENCODED_RUSTFLAGS"
            | "RUSTC"
            | "RUSTC_WRAPPER"
            | "RUSTC_WORKSPACE_WRAPPER"
            | "RUSTUP_TOOLCHAIN"
            | "VCINSTALLDIR"
            | "VCTOOLSINSTALLDIR"
            | "VCTOOLSVERSION"
            | "WINDOWSSDKDIR"
            | "WINDOWSSDKVERSION"
            | "UCRTVERSION"
            | "UNIVERSALCRTSDKDIR"
            | "LIB"
            | "INCLUDE"
            | "LINK"
            | "_LINK_"
            | "CL"
    ) || ["CARGO_BUILD_", "CARGO_PROFILE_", "CARGO_TARGET_"]
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

/// Options that point at programs or files this capture cannot identify.
fn opaque(name: &str) -> bool {
    matches!(
        name,
        "RUSTC" | "RUSTC_WRAPPER" | "RUSTC_WORKSPACE_WRAPPER" | "CARGO_BUILD_RUSTC"
    ) || name == "CARGO_BUILD_RUSTC_WRAPPER"
}

/// The configuration files Cargo reads for a build in `dir`.
fn configurations(dir: &Path) -> Vec<PathBuf> {
    let mut homes: Vec<PathBuf> = dir.ancestors().map(|held| held.join(".cargo")).collect();
    let home = std::env::var_os("CARGO_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("USERPROFILE").map(|user| PathBuf::from(user).join(".cargo")));
    homes.extend(home);
    homes
        .iter()
        .flat_map(|held| [held.join("config"), held.join("config.toml")])
        .collect()
}

/// The options of this moment: their digest, and whether they can all be
/// identified, so that a library built under them may be reused.
fn options(dir: &Path) -> io::Result<(u64, bool)> {
    let mut hash = Fnv::new();
    let mut reusable = true;
    for file in configurations(dir) {
        match fs::read(&file) {
            Ok(bytes) => {
                let text = String::from_utf8_lossy(&bytes);
                reusable &= !["rustc-wrapper", "rustc-workspace-wrapper", "include"]
                    .iter()
                    .any(|indirect| text.contains(indirect));
                hash.blob(file.as_os_str().as_encoded_bytes());
                hash.blob(&bytes);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    let mut held: Vec<(String, OsString)> = std::env::vars_os()
        .map(|(name, value)| (name.to_string_lossy().to_ascii_uppercase(), value))
        .filter(|(name, _)| counts(name))
        .collect();
    held.sort();
    for (name, value) in held {
        reusable &= !opaque(&name);
        hash.blob(name.as_bytes());
        hash.blob(value.as_encoded_bytes());
    }
    Ok((hash.finish(), reusable))
}

fn program(variable: &str, fallback: &'static str) -> OsString {
    match std::env::var_os(variable) {
        Some(held) => held,
        None => OsString::from(fallback),
    }
}

/// What one build runs with.
pub(crate) struct BuildEnvironment {
    pub engine: Engine,
    pub cargo: OsString,
    dir: PathBuf,
    /// The text of the toolchain, the engine and the options.
    pub text: String,
    /// Whether an identical build may stand for this one.
    pub reusable: bool,
}

impl BuildEnvironment {
    /// Ask the tools, from the directory of the crate, what they are.
    pub fn capture(
        dir: &Path,
        engine: Option<&Path>,
        cancel: &AtomicBool,
    ) -> Result<Self, Failure> {
        let engine = Engine::capture(engine, cancel)?;
        let cargo = program("CARGO", "cargo");
        let rustc = program("RUSTC", "rustc");
        let ask = |tool: &OsString| {
            let mut command = Command::new(tool);
            command
                .arg("-vV")
                .current_dir(dir)
                .env("RUSTUP_TOOLCHAIN", TOOLCHAIN);
            said(command, cancel)
        };
        let compiler = ask(&rustc)?;
        let states = |key: &str, value: &str| {
            compiler
                .lines()
                .any(|line| line.strip_prefix(key).map(str::trim) == Some(value))
        };
        if !states("host:", TARGET) || !states("release:", TOOLCHAIN) {
            let why = ["rustc ", TOOLCHAIN, " for ", TARGET, " is required"].concat();
            return Err(io::Error::other(why).into());
        }
        let (held, reusable) = options(dir)?;
        let text = [
            &compiler,
            &ask(&cargo)?,
            "engine ",
            &engine.text(),
            "\noptions ",
            &hex(held),
            "\n",
        ]
        .concat();
        Ok(Self {
            engine,
            cargo,
            dir: dir.to_path_buf(),
            text,
            reusable,
        })
    }

    /// Cargo as this environment runs it, writing its output under `target`.
    pub fn command(&self, target: &Path, arguments: &[&str]) -> Command {
        let mut command = Command::new(&self.cargo);
        command
            .args(arguments)
            .current_dir(&self.dir)
            .env(ENGINE, &self.engine.path)
            .env("RUSTUP_TOOLCHAIN", TOOLCHAIN)
            .env("CARGO_TARGET_DIR", target)
            // Intermediates too: a build directory shared between stores by
            // the user's own configuration would mix their programs.
            .env("CARGO_BUILD_BUILD_DIR", target)
            .env("CARGO_TERM_COLOR", "never");
        command
    }

    /// Whether the engine and the options are still what was captured.
    pub fn unchanged(&self) -> io::Result<bool> {
        let (held, _) = options(&self.dir)?;
        let engine = digest(&self.engine.path)? == self.engine.sum;
        Ok(engine
            && self
                .text
                .ends_with(&["\noptions ", &hex(held), "\n"].concat()))
    }
}
