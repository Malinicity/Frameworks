//! `export`: the Export of the editor without its form. The preset is one of
//! the project, the game is written inside the project, a file that is there is
//! only replaced when asked, and trust is asked again when the work runs.

use super::access::Workspace;
use super::compile::{Compiled, Program, artifact, content_hash, line, named, profile, program};
use super::contract::{Code, Refusal, Verb, text};
use super::making::{admitted, consent, stopped};
use super::manifests::manifests;
use super::params::{Params, wrong};
use super::project::{going_on, whole};
use crate::studio::Making;
use builder::{Json, Level};
use std::cell::Cell;
use std::path::PathBuf;

/// What the request asks of the export.
struct Order {
    preset: String,
    output: Option<String>,
    replace: bool,
    dry_run: bool,
    /// The content the project is expected to still compile to.
    expected: Option<String>,
}

/// Where the game goes.
struct Target {
    /// As the request or the preset writes it.
    written: String,
    path: PathBuf,
    replaces: bool,
}

/// The preset the order names, and its place in the project for the game.
fn target(workspace: &Workspace, order: &Order) -> Result<Target, Refusal> {
    let presets = builder::presets(workspace.folder().path());
    let presets = presets.map_err(|error| Refusal::new(Code::Unreadable, error.to_string()))?;
    let preset = presets.iter().find(|held| held.name == order.preset);
    let preset = preset.ok_or_else(|| {
        let why = [
            "The project has no Windows Desktop preset named ",
            &order.preset,
        ]
        .concat();
        Refusal::new(Code::NotFound, why)
    })?;
    let written = match &order.output {
        Some(output) => output,
        None => &preset.output,
    };
    let written = written.trim().to_owned();
    if written.is_empty() {
        return Err(wrong("output", "given, as the preset names no file"));
    }
    let path = workspace.locate_for_writing(&written)?;
    let program = path.extension();
    if !program.is_some_and(|held| held.eq_ignore_ascii_case("exe")) {
        return Err(wrong("output", "a file that ends in .exe"));
    }
    let replaces = path.is_file();
    Ok(Target {
        written,
        path,
        replaces,
    })
}

/// What the compiler makes of the project; a project without documents still
/// has a game, made of what else it declares.
fn compiled(workspace: &Workspace) -> Result<(Program, bool), Refusal> {
    let held = whole(workspace)?;
    if held.is_empty() {
        manifests(workspace)?;
        let nothing = Program {
            generated: None,
            refusals: Vec::new(),
            warnings: Vec::new(),
        };
        return Ok((nothing, true));
    }
    let program = program(workspace, &held, false)?;
    let compiles = program.generated.is_some();
    Ok((program, compiles))
}

fn stale() -> Refusal {
    let why = "The project no longer compiles to the content that was expected";
    Refusal::new(Code::StaleRevision, why)
}

pub(crate) fn export(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let profile = profile(&mut params)?;
    let order = Order {
        preset: params.text("preset")?,
        output: params.optional_text("output")?,
        replace: params.flag("replace")? == Some(true),
        dry_run: params.flag("dry_run")? == Some(true),
        expected: params.optional_text("content_hash")?,
    };
    let accepted = consent(params.optional_text("accept_changes")?);
    params.end()?;
    let making = Making {
        consent: accepted,
        ..admitted(workspace, profile)?
    };
    going_on(workspace)?;
    let claimed = making.claimed();
    claimed.map_err(|why| Refusal::new(Code::NotAProject, why))?;
    let target = target(workspace, &order)?;
    if target.replaces && !order.replace && !order.dry_run {
        let why = [&target.written, " is there; replace has to say so"].concat();
        return Err(Refusal::new(Code::ConfirmationRequired, why));
    }
    let (program, compiles) = compiled(workspace)?;
    let hash = content_hash(program.generated.as_ref());
    let expected = order.expected.as_deref();
    if expected.is_some_and(|expected| hash != text(expected)) {
        return Err(stale());
    }
    let result = Vec::from([
        ("profile", text(named(profile))),
        ("preset", text(&order.preset)),
        ("file", text(&target.written)),
        ("replaces", Json::Bool(target.replaces)),
        ("dry_run", Json::Bool(order.dry_run)),
        ("compiles", Json::Bool(compiles)),
        ("content_hash", hash),
        ("refusals", Json::List(program.refusals)),
        ("warnings", Json::List(program.warnings)),
    ]);
    let answer = |mut result: Vec<(&'static str, Json)>, made: Option<(Json, Vec<Json>, Json)>| {
        let exported = made.is_some();
        let (built, lines, files) = match made {
            Some(made) => made,
            None => (Json::Null, Vec::new(), Json::List(Vec::new())),
        };
        result.extend([
            ("output", Json::List(lines)),
            ("built", built),
            ("files", files),
            ("exported", Json::Bool(exported)),
        ]);
        Compiled::of(Verb::Export, !compiles, result)
    };
    if !compiles || order.dry_run {
        return Ok(answer(result, None));
    }
    going_on(workspace)?;
    let ready = making.ready();
    ready.map_err(|why| Refusal::new(Code::RecoveryRequired, why))?;
    let changed = Cell::new(false);
    // The build reads the files again: what was expected has to be what it read.
    let still = || {
        let Some(expected) = expected else {
            return Ok(());
        };
        let (now, _) = compiled(workspace).map_err(|why| why.message)?;
        if content_hash(now.generated.as_ref()) == text(expected) {
            return Ok(());
        }
        changed.set(true);
        Err(stale().message)
    };
    let wanted = (order.preset.as_str(), target.path.as_path(), order.replace);
    let done = making.package(wanted, &still, &workspace.toolchain().cancel);
    let (made, receipt) = done.map_err(|why| {
        if changed.get() {
            stale()
        } else {
            stopped(workspace, &making, why)
        }
    })?;
    let built = made.generation.as_ref().map_or(Json::Null, artifact);
    let notes = made.notes.iter().take(workspace.limits().items);
    let notes = notes.map(|held| line(Level::Note, held, None)).collect();
    let files = receipt.files.iter().map(|file| text(file)).collect();
    Ok(answer(result, Some((built, notes, Json::List(files)))))
}
