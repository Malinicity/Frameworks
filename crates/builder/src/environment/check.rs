//! Asking the machine whether it can author, and saying everything it lacks.

use super::findings::{Component, Finding, FindingKind, Refusal};
use super::setup::lay_out;
use super::{Engine, Private, Tools, cargo_home, disk, options};
use crate::platform::{DESCRIPTOR_TAG, PROGRAM_EXTENSION};
use crate::run::{Failure, capture};
use crate::store::Profile;
use compiler::Generated;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::MetadataExt;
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
/// or else the one under the user's data.
pub(super) fn kept(engine: &Path, data: Option<PathBuf>) -> Option<PathBuf> {
    let beside = engine.parent()?;
    if CONTAINED.iter().any(|mark| beside.join(mark).exists()) {
        Some(beside.join("editor_data"))
    } else {
        data.map(|data| data.join("godot"))
    }
}

/// Where programs keep the user's data: `told` by `XDG_DATA_HOME` when it is
/// an absolute path, else `.local/share` of the `home` folder.
pub(super) fn data_home(told: Option<OsString>, home: Option<OsString>) -> Option<PathBuf> {
    told.map(PathBuf::from)
        .filter(|held| held.is_absolute())
        .or_else(|| home.map(|home| PathBuf::from(home).join(".local/share")))
}

fn user_data() -> Option<PathBuf> {
    data_home(std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME"))
}

/// The export templates of the engine `version`, such as `4.8.stable`, in the
/// folder of its data.
fn templates(version: &str, data: &Path) -> Option<[PathBuf; 2]> {
    let end = version.find("stable")? + "stable".len();
    let folder = data.join("export_templates").join(version.get(..end)?);
    Some(["debug", "release"].map(|profile| {
        folder.join([DESCRIPTOR_TAG, "_", profile, ".", PROGRAM_EXTENSION].concat())
    }))
}

/// What the export of one profile lacks: the template `named` by the preset,
/// or else the one installed for the `engine`.
pub(crate) fn missing_template(engine: &Engine, profile: Profile, named: &str) -> Option<Finding> {
    let held = if named.is_empty() {
        let data = kept(&engine.path, user_data());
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
    lay_out(generated, dir)?;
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

/// The volume that has `path`, as the nearest of its folders that is there says.
fn volume(path: &Path) -> Option<u64> {
    path.ancestors()
        .find_map(|held| fs::metadata(held).ok())
        .map(|held| held.dev())
}

/// The volumes of the store and of Cargo's home, warned about when they may not
/// hold a setup.
pub(super) fn room(root: &Path, free: impl Fn(&Path) -> Option<u64>, report: &mut CheckReport) {
    let home = cargo_home();
    let same = home
        .as_deref()
        .is_some_and(|home| volume(home) == volume(root));
    let wanted = [
        (
            "the game store",
            Some(root.to_path_buf()),
            STORE_ROOM + if same { HOME_ROOM } else { 0 },
        ),
        ("Cargo's home", home.filter(|_| !same), HOME_ROOM),
    ];
    if let Some(bytes) = free(root) {
        let shown = [&(bytes / GIB).to_string(), " GiB free"].concat();
        report.versions.push((Component::Disk, shown));
    }
    for (name, path, needed) in wanted {
        let Some(path) = path else {
            continue;
        };
        let lack = |kind: FindingKind, detail: String| Finding::new(Component::Disk, kind, detail);
        match free(&path) {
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
        let linker = tools.native.linker_version.clone();
        report.versions.push((Component::Linker, linker));
        report
            .versions
            .push((Component::SystemLibraries, tools.native.version.clone()));
        report.take(options(&root.join("crates")))?;
        if let Some(generated) = generated {
            let private = Private::new(root)?;
            report.take(dependencies(tools, generated, &private.0, cancel))?;
        }
    }
    if let (Some(tools), Some(engine)) = (&tools, &engine) {
        report.identity = Some([tools.text.as_str(), "engine ", &engine.text()].concat());
    }
    if let Some(engine) = &engine {
        let data = kept(&engine.path, user_data());
        let lack = lacking_templates(purpose, &engine.version, data);
        report.findings.extend(lack);
    }
    room(root, disk::free, &mut report);
    Ok(report)
}
