//! Asking the machine whether it can author, and saying everything it lacks.

use super::findings::{Component, Finding, FindingKind, Refusal};
use super::{Engine, Private, Tools, cargo_home, disk, msvc, options, system};
use crate::run::{Failure, capture};
use crate::store::Profile;
use compiler::Generated;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

const GIB: u64 = 1 << 30;
/// Below these, setting up may fill a volume.
const STORE_ROOM: u64 = 10 * GIB;
const HOME_ROOM: u64 = 5 * GIB;

/// What the machine is asked to be able to do.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Purpose {
    Build,
    Export,
    RunPublished,
}

/// What a check found. The environment is validated when nothing is lacking;
/// only a build that loads in the engine verifies it.
#[derive(Clone, Debug, Default)]
pub struct CheckReport {
    pub findings: Vec<Finding>,
    /// What may stop a setup, without blocking a build.
    pub warnings: Vec<Finding>,
    pub versions: Vec<(Component, String)>,
    /// What identifies the validated environment, when there is one.
    pub identity: Option<String>,
}

impl CheckReport {
    pub fn ready(&self) -> bool {
        self.findings.is_empty()
    }

    fn take<T>(&mut self, asked: Result<T, Refusal>) -> Result<Option<T>, Failure> {
        match asked {
            Ok(held) => Ok(Some(held)),
            Err(Refusal::Lacks(found)) => {
                self.findings.extend(found);
                Ok(None)
            }
            Err(Refusal::Failed(failure)) => Err(failure),
        }
    }
}

/// What makes an engine keep its data beside itself, as the one of Steam does.
const CONTAINED: [&str; 2] = ["._sc_", "_sc_"];

/// The folder of the data of the `engine`: its own when it is self-contained,
/// or else the one under the user's application data.
pub(super) fn kept(engine: &Path, data: Option<PathBuf>) -> Option<PathBuf> {
    let beside = engine.parent()?;
    if CONTAINED.iter().any(|mark| beside.join(mark).exists()) {
        Some(beside.join("editor_data"))
    } else {
        data.map(|data| data.join("Godot"))
    }
}

/// The export templates of the engine `version`, such as `4.8.stable`, in the
/// folder of its data.
fn templates(version: &str, data: &Path) -> Option<[PathBuf; 2]> {
    let end = version.find("stable")? + "stable".len();
    let folder = data.join("export_templates").join(version.get(..end)?);
    Some(
        ["debug", "release"]
            .map(|profile| folder.join(["windows_", profile, "_x86_64.exe"].concat())),
    )
}

/// What the export of one profile lacks: the template `named` by the preset,
/// or else the one installed for the `engine`.
pub(crate) fn missing_template(engine: &Engine, profile: Profile, named: &str) -> Option<Finding> {
    let held = if named.is_empty() {
        let data = kept(&engine.path, std::env::var_os("APPDATA").map(PathBuf::from));
        let held = data.and_then(|data| templates(&engine.version, &data));
        held.map(|[debug, release]| match profile {
            Profile::Debug => debug,
            Profile::Release => release,
        })
    } else {
        Some(PathBuf::from(named))
    };
    if held.is_some_and(|file| file.is_file()) {
        return None;
    }
    let why = if named.is_empty() {
        "export templates for this engine version are not installed"
    } else {
        "the preset names an export template that is not there"
    };
    let component = Component::ExportTemplates;
    Some(Finding::new(component, FindingKind::Missing, why))
}

/// What an export lacks when the templates of the engine are not installed.
/// Building and running need none.
pub(super) fn lacking_templates(
    purpose: Purpose,
    version: &str,
    data: Option<PathBuf>,
) -> Option<Finding> {
    let installed = data
        .and_then(|data| templates(version, &data))
        .is_some_and(|held| held.iter().all(|file| file.is_file()));
    if purpose != Purpose::Export || installed {
        return None;
    }
    let why = "export templates for this engine version are not installed";
    Some(Finding::new(
        Component::ExportTemplates,
        FindingKind::Missing,
        why,
    ))
}

/// Whether the approved dependencies of the game crate are here already.
fn dependencies(
    tools: &Tools,
    generated: &Generated,
    dir: &Path,
    cancel: &AtomicBool,
) -> Result<(), Refusal> {
    fs::create_dir_all(dir.join("src"))?;
    for file in &generated.files {
        fs::write(dir.join(&file.path), &file.text)?;
    }
    fs::write(dir.join("Cargo.lock"), crate::store::APPROVED_LOCK)?;
    let metadata = ["metadata", "--offline", "--locked", "--format-version", "1"];
    let command = tools.cargo(dir, &metadata);
    let answer = capture(command, cancel, super::LINKING)?;
    if !answer.success {
        let why = [
            "not all are available offline: ",
            super::last_words(&answer.stderr),
        ]
        .concat();
        return Err(Finding::new(Component::Dependencies, FindingKind::Missing, why).into());
    }
    Ok(())
}

/// The volumes of the store and of Cargo's home, warned about when they may not
/// hold a setup.
pub(super) fn room(root: &Path, told: &str, report: &mut CheckReport) {
    let home = cargo_home();
    let same = home
        .as_deref()
        .is_some_and(|home| home.components().next() == root.components().next());
    let wanted = [
        (
            "the game store",
            Some(root.to_path_buf()),
            STORE_ROOM + if same { HOME_ROOM } else { 0 },
        ),
        ("Cargo's home", home.filter(|_| !same), HOME_ROOM),
    ];
    if let Some(free) = disk::free(told, root) {
        let shown = [&(free / GIB).to_string(), " GiB free"].concat();
        report.versions.push((Component::Disk, shown));
    }
    for (name, path, needed) in wanted {
        let Some(path) = path else {
            continue;
        };
        let lack = |kind: FindingKind, detail: String| Finding::new(Component::Disk, kind, detail);
        match disk::free(told, &path) {
            None => {
                let why = ["the free space of ", name, " cannot be measured"].concat();
                report.warnings.push(lack(FindingKind::Unverified, why));
            }
            Some(free) if free < needed => {
                let why = [
                    name,
                    " has ",
                    &(free / GIB).to_string(),
                    " GiB free; set up needs about ",
                    &(needed / GIB).to_string(),
                    " GiB",
                ]
                .concat();
                report
                    .warnings
                    .push(lack(FindingKind::InsufficientSpace, why));
            }
            Some(_) => {}
        }
    }
}

/// Look at the machine anew for `purpose`, writing only under `root`. The
/// generated game crate, when given, is what dependencies are checked against.
pub fn check(
    purpose: Purpose,
    engine: Option<&Path>,
    root: &Path,
    generated: Option<&Generated>,
    cancel: &AtomicBool,
) -> Result<CheckReport, Failure> {
    let mut report = CheckReport::default();
    let engine = report.take(Engine::capture(engine, cancel))?;
    if let Some(engine) = &engine {
        report
            .versions
            .push((Component::Godot, engine.version.clone()));
    }
    if purpose == Purpose::RunPublished {
        return Ok(report);
    }
    fs::create_dir_all(root)?;
    let tools = report.take(Tools::detect(root, cancel))?;
    if let Some(tools) = &tools {
        let release = tools
            .rust
            .text
            .lines()
            .find_map(|line| line.strip_prefix("release: "));
        let release = release.map_or("", |held| held).to_string();
        report.versions.push((Component::Rust, release.clone()));
        report.versions.push((Component::Cargo, release));
        let tool_version = tools.msvc.vars.get(msvc::TOOLS_VERSION);
        let tool_version = tool_version.map(|held| held.to_string_lossy().into_owned());
        report
            .versions
            .push((Component::Msvc, tool_version.into_iter().collect()));
        report
            .versions
            .push((Component::Sdk, tools.msvc.sdk.version.clone()));
        report.take(options(&root.join("crates"), &tools.msvc))?;
        if let Some(generated) = generated {
            let private = Private::new(root)?;
            report.take(dependencies(tools, generated, &private.0, cancel))?;
        }
    }
    if let (Some(tools), Some(engine)) = (&tools, &engine) {
        report.identity = Some([tools.text.as_str(), "engine ", &engine.text()].concat());
    }
    if let Some(engine) = &engine {
        let data = kept(&engine.path, std::env::var_os("APPDATA").map(PathBuf::from));
        let lack = lacking_templates(purpose, &engine.version, data);
        report.findings.extend(lack);
    }
    match system()
        .map_err(Failure::from)
        .and_then(|system| disk::volumes(&system, cancel))
    {
        Ok(told) => room(root, &told, &mut report),
        Err(Failure::Cancelled) => return Err(Failure::Cancelled),
        Err(Failure::Process(error)) => report.warnings.push(Finding::new(
            Component::Disk,
            FindingKind::Unverified,
            error.to_string(),
        )),
    }
    Ok(report)
}
