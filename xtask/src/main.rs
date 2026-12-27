mod architecture;
mod consumer;
mod installer;
mod json;
mod mandatory;
mod naming;
mod native;
mod network;
mod package;
mod process;
mod scratch;
mod sources;

use process::{Runner, failure, write_line};
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

/// Rust sources, the templates of generated crates included.
fn rust_owned(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.ends_with(".rs") || name.ends_with(".rs.tmpl"))
}

fn source_limits(path: &Path) -> io::Result<()> {
    for item in fs::read_dir(path)? {
        let item = item?;
        let path = item.path();
        if item.file_type()?.is_dir() {
            source_limits(&path)?;
        } else if rust_owned(&path) {
            let count = fs::read_to_string(&path)?.lines().count();
            if count > 450 {
                return Err(failure(
                    [
                        &path.to_string_lossy(),
                        ": ",
                        &count.to_string(),
                        " lines exceeds 450",
                    ]
                    .concat(),
                ));
            }
        }
    }
    Ok(())
}

fn lint(runner: &mut Runner, visual_only: bool) -> io::Result<()> {
    // Clippy cannot distinguish these gdext-generated calls from direct calls.
    prohibited(
        runner,
        "format[_]args(_nl)?|godot[_](print|warn|error|script_error|script_warn)",
        "prohibited first-party formatting construct",
    )?;
    // A second shell language ties a build to one system, and is scripting.
    prohibited(
        runner,
        "[Pp]ower[Ss]hell|p[w]sh",
        "prohibited first-party call into a shell language",
    )?;
    let mut args = vec!["clippy"];
    scope(&mut args, visual_only);
    args.extend(["--all-targets", "--all-features", "--", "-D", "warnings"]);
    runner.cargo("clippy", &args)?;
    Ok(())
}

/// Refuse `pattern` as a word of the first-party Rust source, which is what
/// Git holds or is about to, templates included.
fn prohibited(runner: &mut Runner, pattern: &str, why: &str) -> io::Result<()> {
    let output = Command::new("git")
        .args([
            "grep",
            "--untracked",
            "--exclude-standard",
            "-n",
            "-w",
            "-E",
        ])
        .args([pattern, "--", "*.rs", "*.rs.tmpl"])
        .output()?;
    match output.status.code() {
        Some(1) => Ok(()),
        Some(0) => {
            runner.note(&String::from_utf8_lossy(&output.stdout))?;
            Err(failure(why))
        }
        _ => {
            runner.note(&String::from_utf8_lossy(&output.stderr))?;
            Err(failure("source policy check could not run"))
        }
    }
}

fn scope(args: &mut Vec<&str>, visual_only: bool) {
    if visual_only {
        args.extend([
            "-p", "visual", "-p", "editor", "-p", "gas_core", "-p", "xtask",
        ]);
    } else {
        args.push("--workspace");
    }
}

fn check(runner: &mut Runner, visual_only: bool) -> io::Result<()> {
    source_limits(Path::new("crates/visual/src"))?;
    source_limits(Path::new("crates/compiler/src"))?;
    source_limits(Path::new("crates/builder/src"))?;
    source_limits(Path::new("crates/debugger/src"))?;
    source_limits(Path::new("crates/godot/src"))?;
    source_limits(Path::new("crates/editor/src"))?;
    source_limits(Path::new("crates/gas_core/src"))?;
    source_limits(Path::new("crates/gas_godot/src"))?;
    source_limits(Path::new("crates/snapshot/src"))?;
    source_limits(Path::new("crates/inventory_core/src"))?;
    source_limits(Path::new("crates/quest_core/src"))?;
    source_limits(Path::new("crates/dialogue_core/src"))?;
    source_limits(Path::new("crates/rpg_godot/src"))?;
    source_limits(Path::new("crates/states_core/src"))?;
    source_limits(Path::new("crates/states_godot/src"))?;
    sources::check(runner)?;
    naming::check(runner)?;
    architecture::check(runner)?;
    runner.cargo("format", &["fmt", "--all", "--", "--check"])?;
    // Clippy also compiles/checks the selected targets and features.
    lint(runner, visual_only)
}

/// Tests write under the repository's own `target`, wherever Cargo builds to.
fn clear_scratch(runner: &mut Runner) -> io::Result<()> {
    let stayed = scratch::clear(Path::new("target"))?;
    if stayed.is_empty() {
        return Ok(());
    }
    let listed = stayed.join(", ");
    runner.note(&["FRAMEWORKS_SCRATCH_LEFT ", &listed].concat())
}

fn test(runner: &mut Runner, visual_only: bool) -> io::Result<()> {
    if !visual_only {
        native::build_development(runner)?;
    }
    let mut args = vec!["test"];
    scope(&mut args, visual_only);
    args.push("--all-features");
    if visual_only {
        // The visual check runs no engine; `test` and `verify` run these.
        args.extend(["--", "--skip", "::with_engine::"]);
    }
    runner.cargo("tests", &args)?;
    Ok(())
}

fn run(runner: &mut Runner) -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let action = args.next().and_then(|value| value.into_string().ok());
    let mut godot = None;
    let mut open = false;
    let mut templates = None;
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--godot") if godot.is_none() => {
                godot = Some(PathBuf::from(
                    args.next().ok_or_else(|| failure("missing Godot path"))?,
                ));
            }
            Some("--templates") if templates.is_none() => {
                templates = Some(PathBuf::from(
                    args.next()
                        .ok_or_else(|| failure("missing export template path"))?,
                ));
            }
            Some("--open") if !open => open = true,
            _ => {
                return Err(failure(
                    ["unknown argument: ", &arg.to_string_lossy()].concat(),
                ));
            }
        }
    }
    if templates.is_some() && action.as_deref() != Some("export") {
        return Err(failure("--templates is only valid with export"));
    }
    match action.as_deref() {
        Some("visual") if !open && godot.is_none() => {
            runner.run("rust", Path::new("rustc"), &["-vV"], 30)?;
            check(runner, true)?;
            test(runner, true)?;
            runner.note("FRAMEWORKS_VISUAL_VERIFY_PASS (Godot, GUI and export NOT_RUN)")
        }
        Some("lint") if !open => {
            native::prepare(runner, godot)?;
            lint(runner, false)?;
            runner.note("FRAMEWORKS_LINT_PASS (native tests NOT_RUN)")
        }
        Some("check") if !open => {
            native::prepare(runner, godot)?;
            check(runner, false)?;
            runner.note("FRAMEWORKS_CHECK_PASS (native tests NOT_RUN)")
        }
        Some("test") if !open => {
            native::prepare(runner, godot)?;
            test(runner, false)?;
            clear_scratch(runner)?;
            runner.note(
                "FRAMEWORKS_TEST_PASS (standalone native verification, consumer, GUI and export NOT_RUN)",
            )
        }
        Some("verify" | "export") if !open => {
            let engine = native::prepare(runner, godot)?;
            // The ignored tests that export are given the chosen templates.
            if let Some(path) = &templates {
                let path = std::path::absolute(path)?;
                runner.give(
                    "FRAMEWORKS_AOT_TEMPLATES",
                    path.to_string_lossy().into_owned(),
                );
            }
            check(runner, false)?;
            test(runner, false)?;
            mandatory::run(runner)?;
            native::verify(runner, &engine)?;
            if action.as_deref() == Some("export") {
                consumer::verify_exports(runner, &engine, templates)?;
                clear_scratch(runner)?;
                runner.note("FRAMEWORKS_LOCAL_VERIFY_PASS (GUI NOT_RUN)")
            } else {
                clear_scratch(runner)?;
                runner.note("FRAMEWORKS_LOCAL_VERIFY_PASS (GUI and export NOT_RUN)")
            }
        }
        Some("installer") if !open => {
            native::prepare(runner, godot)?;
            sources::check(runner)?;
            package::package(runner)?;
            let out = Path::new("target/package");
            installer::build(runner, Path::new(package::OUT), out)?;
            runner.note("FRAMEWORKS_INSTALLER_PASS (verification NOT_RUN)")
        }
        Some("package") if !open => {
            native::prepare(runner, godot)?;
            sources::check(runner)?;
            package::package(runner)?;
            runner.note("FRAMEWORKS_PACKAGE_PASS (verification NOT_RUN)")
        }
        Some("editor") => {
            let engine = if godot.is_some() {
                let path = native::prepare(runner, godot)?;
                native::build_development(runner)?;
                Some(path)
            } else {
                None
            };
            runner.cargo("desktop-build", &["build", "-p", "editor"])?;
            runner.note("FRAMEWORKS_DESKTOP_BUILD_PASS (verification NOT_RUN)")?;
            if open {
                let program = ["editor", env::consts::EXE_SUFFIX].concat();
                let mut app =
                    std::process::Command::new(native::target_dir().join("debug").join(program));
                if let Some(path) = engine {
                    app.env("GDRUST_GODOT_BIN", path);
                }
                app.spawn()?;
            }
            Ok(())
        }
        _ => Err(failure(
            "usage: cargo xtask visual|lint|check|test|verify|export [--godot PATH] [--templates PATH] | editor [--godot PATH] [--open] | package [--godot PATH] | installer [--godot PATH]",
        )),
    }
}

fn main() -> ExitCode {
    let mut runner = match Runner::new() {
        Ok(runner) => runner,
        Err(error) => {
            let _result = write_line(io::stderr().lock(), &error.to_string());
            return ExitCode::FAILURE;
        }
    };
    let began = Instant::now();
    let result = runner
        .run("revision", Path::new("git"), &["rev-parse", "HEAD"], 30)
        .and_then(|_| runner.run("worktree", Path::new("git"), &["status", "--short"], 30))
        .and_then(|_| run(&mut runner));
    let outcome = if result.is_ok() { "PASS" } else { "FAIL" };
    let taken = began.elapsed().as_millis().to_string();
    let total = runner.note(&["TOTAL ", outcome, " ", &taken, " ms"].concat());
    // What failed is said even when the time of it could not be written.
    match result.and(total) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            let message = ["FRAMEWORKS_LOCAL_FAIL: ", &error.to_string()].concat();
            if let Err(log_error) = runner.note(&message) {
                let detail = [
                    message.as_str(),
                    "; logging failed: ",
                    &log_error.to_string(),
                ]
                .concat();
                let _result = write_line(io::stderr().lock(), &detail);
            }
            ExitCode::FAILURE
        }
    }
}
