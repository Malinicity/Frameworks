//! The Microsoft linker and the Windows kit, found the way Visual Studio says
//! and taken only when everything a link asks for is there.

use super::PATIENCE;
use super::findings::{Component, Finding, FindingKind, Refusal};
use crate::json::{Json, parse};
use crate::paths;
use crate::run::{capture, capture_raw};
use std::ffi::{OsStr, OsString};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::AtomicBool;

pub(super) const TOOLS_DIR: &str = "VCTOOLSINSTALLDIR";
pub(super) const TOOLS_VERSION: &str = "VCTOOLSVERSION";

/// What a developer prompt says about the compiler and the kit. These decide the
/// library a build makes, so they are part of what identifies it.
pub(super) const KIT: [&str; 9] = [
    "INCLUDE",
    "LIB",
    "VCINSTALLDIR",
    TOOLS_DIR,
    TOOLS_VERSION,
    "WINDOWSSDKDIR",
    "WINDOWSSDKVERSION",
    "UNIVERSALCRTSDKDIR",
    "UCRTVERSION",
];

/// The variables of a developer prompt that a build needs, and no other: the
/// kit's, and where programs and metadata are found.
fn kept() -> impl Iterator<Item = &'static str> {
    KIT.into_iter().chain(["PATH", "LIBPATH"])
}

/// Variables, their names compared the way Windows compares them.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct Vars(Vec<(String, OsString)>);

impl Vars {
    pub fn get(&self, name: &str) -> Option<&OsStr> {
        self.0
            .iter()
            .find(|(held, _)| held.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_os_str())
    }

    pub fn set(&mut self, name: &str, value: impl Into<OsString>) {
        self.0.retain(|(held, _)| !held.eq_ignore_ascii_case(name));
        self.0.push((name.to_string(), value.into()));
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &OsStr)> {
        self.0
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_os_str()))
    }

    /// Those of this process, as a developer prompt would have set them.
    fn inherited() -> Self {
        let mut held = Self::default();
        for name in kept() {
            if let Some(value) = std::env::var_os(name) {
                held.set(name, value);
            }
        }
        held
    }
}

/// The installations `vswhere` tells, newest first and then by path.
pub(super) fn installations(told: &str) -> Option<Vec<PathBuf>> {
    let Json::List(items) = parse(told.trim_start_matches('\u{feff}'))? else {
        return None;
    };
    let mut held: Vec<(Vec<u64>, PathBuf)> = items
        .iter()
        .filter_map(|item| {
            let path = item.get("installationPath")?.text()?;
            let version = item.get("installationVersion")?.text()?;
            let numbers = version
                .split('.')
                .map(|part| part.parse().ok())
                .collect::<Option<Vec<u64>>>()?;
            Some((numbers, PathBuf::from(path)))
        })
        .collect();
    held.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    Some(held.into_iter().map(|(_, path)| path).collect())
}

/// The environment script of an installation, as text that means the same to
/// the shell that runs it, or nothing.
pub(super) fn batch(install: &Path) -> Option<String> {
    let path = install.join("VC\\Auxiliary\\Build\\vcvars64.bat");
    let text = path.to_str()?;
    let rewritten = |held: char| {
        held.is_control() || matches!(held, '"' | '%' | '^' | '&' | '|' | '<' | '>' | '!')
    };
    (!text.chars().any(rewritten)).then(|| text.to_string())
}

/// The variables a build needs out of what `set` wrote in UTF-16.
pub(super) fn variables(told: &[u8]) -> Vars {
    let (units, _) = told.as_chunks::<2>();
    let units: Vec<u16> = units.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    let mut held = Vars::default();
    for line in String::from_utf16_lossy(&units).lines() {
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        if kept().any(|kept| kept.eq_ignore_ascii_case(name)) {
            held.set(name, value);
        }
    }
    held
}

/// Whether the banner a linker writes is Microsoft's.
pub(super) fn microsoft_linker(banner: &str) -> bool {
    banner
        .lines()
        .any(|line| line.starts_with("Microsoft (R) Incremental Linker Version "))
}

/// What the standard library asks the linker for besides `kernel32` and the
/// runtime.
const SYSTEM: [&str; 5] = [
    "ntdll.lib",
    "userenv.lib",
    "ws2_32.lib",
    "dbghelp.lib",
    "synchronization.lib",
];

/// The libraries a link asks for, and the kit version they are all of.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Sdk {
    pub version: String,
    pub files: Vec<PathBuf>,
}

/// The first folder of the list variable `name` that holds `file`.
fn found(vars: &Vars, name: &str, file: &str) -> Option<PathBuf> {
    std::env::split_paths(vars.get(name)?)
        .map(|folder| folder.join(file))
        .find(|path| path.is_file())
}

/// The libraries and headers `vars` points at, all present and of one kit.
pub(super) fn libraries(vars: &Vars) -> Result<Sdk, Finding> {
    let needed = |component: Component, list: &str, file: &str| {
        found(vars, list, file).ok_or_else(|| {
            let why = [file, " is not in ", list].concat();
            Finding::new(component, FindingKind::Missing, why)
        })
    };
    let startup = needed(Component::Msvc, "LIB", "msvcrt.lib")?;
    let runtime = needed(Component::Msvc, "LIB", "vcruntime.lib")?;
    let universal = needed(Component::Sdk, "LIB", "ucrt.lib")?;
    let system = needed(Component::Sdk, "LIB", "kernel32.lib")?;
    let windows = needed(Component::Sdk, "INCLUDE", "Windows.h")?;
    let standard = needed(Component::Sdk, "INCLUDE", "stdio.h")?;
    // lib\<version>\<part>\x64\<file> and include\<version>\<part>\<file>.
    let version = |path: &Path, above: usize| {
        path.ancestors()
            .nth(above)
            .and_then(Path::file_name)
            .map(|name| name.to_string_lossy().into_owned())
            .into_iter()
            .collect::<String>()
    };
    let versions = [
        version(&universal, 3),
        version(&system, 3),
        version(&windows, 2),
        version(&standard, 2),
    ];
    let [first, ..] = &versions;
    if let Some(other) = versions.iter().find(|held| *held != first) {
        let why = ["the Windows SDK mixes versions ", first, " and ", other].concat();
        return Err(Finding::new(Component::Sdk, FindingKind::Incompatible, why));
    }
    let version = first.clone();
    let mut files = vec![startup, runtime, universal, system];
    for file in SYSTEM {
        files.push(needed(Component::Sdk, "LIB", file)?);
    }
    Ok(Sdk { version, files })
}

/// A validated linker: its variables, its path and its kit.
#[derive(Clone, Debug)]
pub(super) struct Msvc {
    pub vars: Vars,
    pub linker: PathBuf,
    pub sdk: Sdk,
}

/// Take `vars` only when its linker is Microsoft's and its kit is whole.
fn validate(vars: Vars, cancel: &AtomicBool) -> Result<Msvc, Refusal> {
    let unusable = |why: &str| Finding::new(Component::Msvc, FindingKind::Unusable, why);
    let tools = vars
        .get(TOOLS_DIR)
        .ok_or_else(|| Finding::new(Component::Msvc, FindingKind::Missing, "VCToolsInstallDir"))?;
    let linker = Path::new(tools).join("bin\\Hostx64\\x64\\link.exe");
    if paths::ordinary(&linker, false).is_err() {
        return Err(unusable("link.exe for x64 is not there").into());
    }
    let mut command = Command::new(&linker);
    command.envs(vars.iter());
    let banner = capture(command, cancel, PATIENCE)?;
    if !microsoft_linker(&banner.stdout) {
        return Err(unusable("link.exe is not the Microsoft linker").into());
    }
    let sdk = libraries(&vars)?;
    Ok(Msvc { vars, linker, sdk })
}

/// The interpreter that runs an environment script.
pub(super) fn launcher(system: &Path, script: &str) -> Command {
    let mut command = Command::new(system.join("cmd.exe"));
    // It searches its own folder first for bare program names, and the editor's
    // may be a project nobody has allowed.
    command.current_dir(system);
    // Written as is: the quoting of arguments is not the shell's.
    command.raw_arg(["/u /d /s /c \"call \"", script, "\" >nul && set\""].concat());
    command
}

/// The variables the environment script of an installation sets.
pub(super) fn scripted(system: &Path, script: &str, cancel: &AtomicBool) -> Result<Vars, Refusal> {
    let command = launcher(system, script);
    let (success, told) = capture_raw(command, cancel, PATIENCE)?;
    if !success {
        let why = "the environment script of Visual Studio failed";
        return Err(Finding::new(Component::Msvc, FindingKind::Unusable, why).into());
    }
    Ok(variables(&told))
}

/// The installations with the x64 tools, newest first.
fn installed(cancel: &AtomicBool) -> Result<Vec<PathBuf>, Refusal> {
    let missing = |why: &str| Finding::new(Component::Msvc, FindingKind::Missing, why);
    let programs = std::env::var_os("ProgramFiles(x86)")
        .ok_or_else(|| missing("there is no 32-bit program folder"))?;
    let vswhere = PathBuf::from(programs).join("Microsoft Visual Studio\\Installer\\vswhere.exe");
    if !vswhere.is_file() {
        return Err(missing("Visual Studio Build Tools are not installed").into());
    }
    let mut command = Command::new(vswhere);
    command.args([
        "-products",
        "*",
        "-requires",
        "Microsoft.VisualStudio.Component.VC.Tools.x86.x64",
        "-format",
        "json",
        "-utf8",
    ]);
    let answer = capture(command, cancel, PATIENCE)?;
    let held = installations(&answer.stdout)
        .filter(|_| answer.success)
        .ok_or_else(|| {
            let why = "vswhere did not answer";
            Finding::new(Component::Msvc, FindingKind::Unusable, why)
        })?;
    if held.is_empty() {
        return Err(missing("no installation has the x64 C++ tools").into());
    }
    Ok(held)
}

/// The first environment that validates: a developer prompt the editor was
/// started from, else each installation in turn.
pub(super) fn resolve(system: &Path, cancel: &AtomicBool) -> Result<Msvc, Refusal> {
    let inherited = Vars::inherited();
    if inherited.get(TOOLS_DIR).is_some() {
        match validate(inherited, cancel) {
            Ok(held) => return Ok(held),
            Err(Refusal::Lacks(_)) => {}
            Err(failed) => return Err(failed),
        }
    }
    let mut last = None;
    for install in installed(cancel)? {
        let Some(script) = batch(&install).filter(|script| Path::new(script).is_file()) else {
            continue;
        };
        match scripted(system, &script, cancel).and_then(|vars| validate(vars, cancel)) {
            Ok(held) => return Ok(held),
            Err(Refusal::Lacks(found)) => last = Some(found),
            Err(failed) => return Err(failed),
        }
    }
    let mut found: Vec<Finding> = last.into_iter().flatten().collect();
    if found.is_empty() {
        let why = "no installation can be asked for its environment";
        let lack = Finding::new(Component::Msvc, FindingKind::Unusable, why);
        found.push(lack);
    }
    Err(Refusal::Lacks(found))
}
