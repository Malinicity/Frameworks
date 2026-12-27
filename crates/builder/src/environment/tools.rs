//! The compiler, linker and C library a game library is made with, proven by
//! linking a program with them.

use super::findings::{Component, Finding, FindingKind, Refusal, both};
use super::{
    LINKING, PATIENCE, Private, TARGET, TOOLCHAIN, cargo_home, config, digest, disown, last_words,
    linker, toolchain,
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

/// Whether a file of the compiler's own folder of libraries is one it loads. An
/// installation of the system keeps every other library there too.
fn loaded(name: &str) -> bool {
    ["librustc_driver", "libLLVM", "libstd-"]
        .iter()
        .any(|start| name.starts_with(start))
        && name.contains(".so")
}

/// The files of `folder` that `taken` says, in a stable order.
fn matching(folder: &Path, taken: impl Fn(&str) -> bool) -> io::Result<Vec<PathBuf>> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_name().to_str().is_some_and(&taken) {
            found.push(entry.path());
        }
    }
    found.sort();
    Ok(found)
}

/// What compiles besides the two programs: the libraries the compiler loads,
/// the standard library every game library is linked with, and the linker the
/// toolchain brings for the driver to use.
fn parts(rust: &toolchain::Rust) -> io::Result<Vec<(&'static str, PathBuf)>> {
    // The standard library of a target is in `lib/rustlib/<target>/lib`.
    let own = rust
        .libraries
        .ancestors()
        .nth(3)
        .ok_or_else(|| io::Error::other("the compiler has no folder"))?;
    let compiler = matching(own, loaded)?;
    let standard = matching(&rust.libraries, |name| name.ends_with(".rlib"))?;
    let lld = rust.libraries.with_file_name("bin").join("rust-lld");
    let lld = lld.is_file().then_some(("linker", lld));
    Ok(compiler
        .into_iter()
        .map(|path| ("compiler", path))
        .chain(standard.into_iter().map(|path| ("standard", path)))
        .chain(lld)
        .collect())
}

/// What the program at `built` says linked it, when its linker writes it.
fn linked_by(built: &[u8]) -> Option<String> {
    const MARK: &[u8] = b"Linker: ";
    let at = built.windows(MARK.len()).position(|held| held == MARK)?;
    let said = built
        .get(at + MARK.len()..)?
        .split(|byte| *byte == 0)
        .next()?;
    Some(String::from_utf8_lossy(said).into_owned())
}

/// Compile, link and run an empty program with the validated tools, so that a
/// failure of the compiler is told apart from one of the linker or the C
/// library. What linked it is returned, when it says.
fn link(
    rust: &toolchain::Rust,
    native: &linker::Native,
    dir: &Path,
    cancel: &AtomicBool,
) -> Result<Option<String>, Refusal> {
    fs::write(dir.join("probe.rs"), "fn main() {}\n")?;
    let compile = |arguments: &[&OsStr]| {
        let mut command = Command::new(&rust.rustc);
        command.current_dir(dir);
        disown(&mut command);
        command
            .args(["--target", TARGET])
            .args(arguments)
            .arg("probe.rs");
        capture(command, cancel, LINKING)
    };
    let failed = |component: Component, what: &str, said: &str| -> Refusal {
        let why = [what, ": ", last_words(said)].concat();
        Finding::new(component, FindingKind::Unusable, why).into()
    };
    let object = compile(&["--emit=obj".as_ref(), "-o".as_ref(), "probe.o".as_ref()])?;
    if !object.success {
        let what = "the compiler could not compile an empty program";
        return Err(failed(Component::Rust, what, &object.stderr));
    }
    let mut driver = OsString::from("linker=");
    driver.push(&native.linker);
    let linked = compile(&["-C".as_ref(), &driver, "-o".as_ref(), "probe".as_ref()])?;
    if !linked.success {
        let what = "the linker could not build a test program";
        return Err(failed(Component::Linker, what, &linked.stderr));
    }
    let ran = capture(Command::new(dir.join("probe")), cancel, PATIENCE)?;
    if !ran.success {
        let what = "the test program did not run";
        return Err(failed(Component::Linker, what, &ran.stderr));
    }
    Ok(linked_by(&fs::read(dir.join("probe"))?))
}

/// The validated tools of this machine and what identifies them.
#[derive(Clone, Debug)]
pub(super) struct Tools {
    pub(super) rust: toolchain::Rust,
    pub(super) native: linker::Native,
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
        ("Linker", shown(&tools.native.linker)),
        ("C library", tools.native.version.clone()),
    ]))
}

/// The variables that are set and that a build leaves out, because they would
/// change what it makes.
pub fn ignored_variables() -> Vec<String> {
    let names = std::env::vars_os().map(|(name, _)| name.to_string_lossy().into_owned());
    let mut names: Vec<String> = names.filter(|name| config::conflicting(name)).collect();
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
        let native = linker::resolve(&private.0, cancel);
        let (rust, native) = both(rust, native)?;
        let linked = link(&rust, &native, &private.0, cancel)?;

        let mut files = Vec::new();
        let mut text = rust.text.clone();
        let programs = [
            ("rustc", &rust.rustc),
            ("cargo", &rust.cargo),
            ("linker", &native.linker),
        ];
        let parts = parts(&rust)?;
        for (label, path) in programs
            .into_iter()
            .chain(parts.iter().map(|(label, path)| (*label, path)))
            .chain(native.files.iter().map(|path| ("library", path)))
        {
            if cancel.load(Ordering::Acquire) {
                return Err(Failure::Cancelled.into());
            }
            let sum = digest(path)?;
            text.extend([label, " ", &path.to_string_lossy(), " ", &hex(sum), "\n"]);
            files.push((path.clone(), sum));
        }
        text.extend(["libc ", &native.version, "\n"]);
        if let Some(linked) = linked {
            text.extend(["linked by ", &linked, "\n"]);
        }
        let found = Self {
            rust,
            native,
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
