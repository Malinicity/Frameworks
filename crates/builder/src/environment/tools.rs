//! The compiler, linker and kit a game library is made with, proven by linking
//! a program with them.

use super::findings::{Component, Finding, FindingKind, Refusal, both};
use super::{
    LINKING, PATIENCE, Private, TARGET, TOOLCHAIN, cargo_home, config, digest, disown, last_words,
    msvc, system, toolchain,
};
use crate::manifest::hex;
use crate::run::{Failure, capture};
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

/// What compiles besides the two programs: the libraries the compiler loads,
/// the standard library every game library is linked with, and what writes its
/// symbols.
fn parts(rust: &toolchain::Rust, msvc: &msvc::Msvc) -> io::Result<Vec<(&'static str, PathBuf)>> {
    let beside = rust
        .rustc
        .parent()
        .ok_or_else(|| io::Error::other("the compiler has no folder"))?;
    let mut found = Vec::new();
    for (label, folder, kind) in [
        ("compiler", beside, "dll"),
        ("standard", rust.libraries.as_path(), "rlib"),
    ] {
        let mut held = fs::read_dir(folder)?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<io::Result<Vec<_>>>()?;
        held.retain(|path| path.extension().is_some_and(|extension| extension == kind));
        held.sort();
        found.extend(held.into_iter().map(|path| (label, path)));
    }
    for writer in ["mspdbcore.dll", "mspdb140.dll"] {
        let path = msvc.linker.with_file_name(writer);
        if path.is_file() {
            found.push(("symbols", path));
        }
    }
    Ok(found)
}

/// Compile, link and run an empty program with the validated tools, so that a
/// failure of the compiler is told apart from one of the linker or the kit.
fn link(
    rust: &toolchain::Rust,
    msvc: &msvc::Msvc,
    dir: &Path,
    cancel: &AtomicBool,
) -> Result<(), Refusal> {
    fs::write(dir.join("probe.rs"), "fn main() {}\n")?;
    let compile = |arguments: &[&OsStr]| {
        let mut command = Command::new(&rust.rustc);
        command.current_dir(dir);
        disown(&mut command);
        command
            .envs(msvc.vars.iter())
            .args(["--target", TARGET])
            .args(arguments)
            .arg("probe.rs");
        capture(command, cancel, LINKING)
    };
    let failed = |component: Component, what: &str, said: &str| -> Refusal {
        let why = [what, ": ", last_words(said)].concat();
        Finding::new(component, FindingKind::Unusable, why).into()
    };
    let object = compile(&["--emit=obj".as_ref(), "-o".as_ref(), "probe.obj".as_ref()])?;
    if !object.success {
        let what = "the compiler could not compile an empty program";
        return Err(failed(Component::Rust, what, &object.stderr));
    }
    let mut linker = OsString::from("linker=");
    linker.push(&msvc.linker);
    let linked = compile(&["-C".as_ref(), &linker, "-o".as_ref(), "probe.exe".as_ref()])?;
    if !linked.success {
        let what = "the linker could not build a test program";
        return Err(failed(Component::Msvc, what, &linked.stderr));
    }
    let ran = capture(Command::new(dir.join("probe.exe")), cancel, PATIENCE)?;
    if !ran.success {
        let what = "the test program did not run";
        return Err(failed(Component::Msvc, what, &ran.stderr));
    }
    Ok(())
}

/// The validated tools of this machine and what identifies them.
#[derive(Clone, Debug)]
pub(super) struct Tools {
    pub(super) rust: toolchain::Rust,
    pub(super) msvc: msvc::Msvc,
    /// The programs and libraries that decide the output, with their digests.
    files: Vec<(PathBuf, u64)>,
    pub(super) text: String,
}

fn held() -> MutexGuard<'static, Option<Tools>> {
    static HELD: Mutex<Option<Tools>> = Mutex::new(None);
    match HELD.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

/// The programs validated in this session, with where each is, if any were.
pub fn tools_in_use() -> Option<Vec<(&'static str, String)>> {
    let held = held();
    let tools = held.as_ref()?;
    let shown = |path: &Path| path.to_string_lossy().into_owned();
    Some(Vec::from([
        ("Rust compiler", shown(&tools.rust.rustc)),
        ("Cargo", shown(&tools.rust.cargo)),
        ("Toolchain", String::from(TOOLCHAIN)),
        ("Linker", shown(&tools.msvc.linker)),
        ("Windows SDK", tools.msvc.sdk.version.clone()),
    ]))
}

/// The variables that are set and that a build leaves out, because they would
/// change what it makes.
pub fn ignored_variables() -> Vec<String> {
    let names = std::env::vars_os().map(|(name, _)| name.to_string_lossy().into_owned());
    let mut names: Vec<String> = names
        .filter(|name| config::conflicting(&name.to_ascii_uppercase()))
        .collect();
    names.sort_unstable();
    names
}

impl Tools {
    /// Cargo as the validated tools run it in `dir`. Nothing inherited can put
    /// another program in the place of one of them.
    pub(super) fn cargo(&self, dir: &Path, arguments: &[&str]) -> Command {
        let mut command = Command::new(&self.rust.cargo);
        command.current_dir(dir).args(arguments);
        disown(&mut command);
        command
            .envs(self.msvc.vars.iter())
            .env("RUSTC", &self.rust.rustc)
            .env(toolchain::SELECTED, toolchain::name());
        if let Some(home) = cargo_home() {
            command.env("CARGO_HOME", home);
        }
        command
    }

    /// Look for the tools and prove that they link a program.
    pub(super) fn detect(scratch: &Path, cancel: &AtomicBool) -> Result<Self, Refusal> {
        let private = Private::new(scratch)?;
        let rust = toolchain::resolve(&private.0, cancel);
        let msvc = msvc::resolve(&system()?, cancel);
        let (rust, msvc) = both(rust, msvc)?;
        link(&rust, &msvc, &private.0, cancel)?;

        let mut files = Vec::new();
        let mut text = rust.text.clone();
        let programs = [
            ("rustc", &rust.rustc),
            ("cargo", &rust.cargo),
            ("linker", &msvc.linker),
        ];
        let parts = parts(&rust, &msvc)?;
        for (label, path) in programs
            .into_iter()
            .chain(parts.iter().map(|(label, path)| (*label, path)))
            .chain(msvc.sdk.files.iter().map(|path| ("library", path)))
        {
            if cancel.load(Ordering::Acquire) {
                return Err(Failure::Cancelled.into());
            }
            let sum = digest(path)?;
            text.extend([label, " ", &path.to_string_lossy(), " ", &hex(sum), "\n"]);
            files.push((path.clone(), sum));
        }
        text.extend(["sdk ", &msvc.sdk.version, "\n"]);
        let found = Self {
            rust,
            msvc,
            files,
            text,
        };
        *held() = Some(found.clone());
        Ok(found)
    }

    /// The tools validated earlier in this session while their files are still
    /// the same bytes, else looked for again.
    pub(super) fn current(scratch: &Path, cancel: &AtomicBool) -> Result<Self, Refusal> {
        let known = held().clone();
        match known {
            Some(tools) if tools.unchanged() => Ok(tools),
            _ => Self::detect(scratch, cancel),
        }
    }

    pub(super) fn unchanged(&self) -> bool {
        self.files
            .iter()
            .all(|(path, sum)| digest(path).is_ok_and(|held| held == *sum))
    }
}
