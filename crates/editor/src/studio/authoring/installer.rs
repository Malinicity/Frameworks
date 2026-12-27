//! What the installer asks of this machine, without a window: what authoring
//! lacks, and the steps that need the pinned toolchain.

use super::work::{Check, Proof, proof};
use crate::storage::preferences;
use crate::studio::build::store_root;
use crate::studio::run::project::{ENGINE, beside, engine};
use builder::{CheckReport, Component, Step};
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

const USAGE: &str = "editor requirements --report FILE [--into DIR]
editor requirements prepare
";

/// What the arguments ask for.
#[derive(Debug, Eq, PartialEq)]
enum Asked {
    /// Write what lacks to `file`; `into` is where Frameworks is installed.
    Report {
        file: PathBuf,
        into: Option<PathBuf>,
    },
    /// Install the pinned toolchain and fetch what a game is built from.
    Prepare,
}

fn read(words: &[OsString]) -> Option<Asked> {
    let report = |file: &OsString, into: Option<&OsString>| Asked::Report {
        file: PathBuf::from(file),
        into: into.map(PathBuf::from),
    };
    match words {
        [only] if only == "prepare" => Some(Asked::Prepare),
        [flag, file] if flag == "--report" => Some(report(file, None)),
        [flag, file, place, into] if flag == "--report" && place == "--into" => {
            Some(report(file, Some(into)))
        }
        _ => None,
    }
}

pub(crate) fn run(words: Vec<OsString>) -> ExitCode {
    let Some(asked) = read(&words) else {
        _ = io::stderr().write_all(USAGE.as_bytes());
        return ExitCode::from(2);
    };
    let done = match asked {
        Asked::Report { file, into } => looked(into.as_deref())
            .and_then(|held| std::fs::write(file, held).map_err(|error| error.to_string())),
        Asked::Prepare => prepared(),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            _ = io::stderr().write_all([why.as_str(), "\n"].concat().as_bytes());
            ExitCode::FAILURE
        }
    }
}

/// The report of this machine. The engine is the one the user chose or named,
/// else the one already installed with Frameworks, else one on `PATH`.
fn looked(into: Option<&Path>) -> Result<String, String> {
    let root = store_root().ok_or("there is no folder to check in")?;
    let chosen = preferences::file().and_then(|file| preferences::read(&file).engine);
    // With nothing chosen or named, the folder being installed into wins.
    let free = chosen.is_none() && std::env::var_os(ENGINE).is_none();
    let installed = into.filter(|_| free).and_then(beside);
    let found = installed.or_else(|| engine(chosen.as_deref()).ok());
    let found = found.or_else(|| beside(into?));
    let cancel = Arc::new(AtomicBool::new(false));
    let report = Check::new(0, root, found, cancel).run()?;
    Ok(said(&report))
}

/// The steps the editor's own setup runs, which the user consented to in the
/// installer, and then its proof that a graph builds and loads.
fn prepared() -> Result<(), String> {
    let root = store_root().ok_or("there is no folder to set up in")?;
    let generated = proof()?;
    let cancel = Arc::new(AtomicBool::new(false));
    let mut line = |line: &str| _ = io::stdout().write_all([line, "\n"].concat().as_bytes());
    for step in [Step::Toolchain, Step::Dependencies] {
        let done = builder::set_up(step, &root, &generated, &cancel, &mut line);
        done.map_err(|error| error.to_string())?;
    }
    let chosen = preferences::file().and_then(|file| preferences::read(&file).engine);
    // Without an engine there is nothing to load it in: the editor asks for one.
    let Ok(engine) = engine(chosen.as_deref()) else {
        return Ok(());
    };
    line("Building and loading a first graph. This takes a few minutes.");
    Proof::new(0, root, Some(engine), cancel).run()?;
    Ok(())
}

const fn name(component: Component) -> &'static str {
    match component {
        Component::Rustup => "rustup",
        Component::Rust => "rust",
        Component::Cargo => "cargo",
        Component::Linker => "linker",
        Component::SystemLibraries => "system-libraries",
        Component::Godot => "godot",
        Component::Disk => "disk",
        Component::ExportTemplates => "export-templates",
        Component::Dependencies => "dependencies",
    }
}

/// The report the installer reads: a line for each thing that lacks.
fn said(report: &CheckReport) -> String {
    if report.ready() {
        return String::from("ready\n");
    }
    let lacking = report.findings.iter().map(|held| name(held.component));
    lacking
        .map(|held| ["missing ", held, "\n"].concat())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::said;
    use builder::{CheckReport, Component, Finding, FindingKind};

    #[test]
    fn the_installer_is_told_each_thing_that_lacks_or_that_nothing_does() {
        let mut report = CheckReport::default();
        assert_eq!(said(&report), "ready\n");
        report.findings = [
            Component::Linker,
            Component::SystemLibraries,
            Component::Godot,
        ]
        .map(|component| Finding {
            component,
            kind: FindingKind::Missing,
            detail: String::new(),
        })
        .into();
        assert_eq!(
            said(&report),
            "missing linker\nmissing system-libraries\nmissing godot\n"
        );
    }
}
