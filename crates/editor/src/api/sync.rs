//! Asking the engine for its interface again, as Sync Project Catalog of the
//! editor does, and keeping it where the editor keeps it.

use super::access::Workspace;
use super::compile::Compiled;
use super::contract::{Code, Refusal, Verb, text};
use super::making::{admitted, state};
use super::params::Params;
use super::project::going_on;
use super::query::count;
use crate::studio;
use builder::{Json, Profile};

/// `sync_catalog`. With the classes of the project its extensions are loaded,
/// which takes its trust; `engine_only` asks the engine alone.
pub(super) fn sync(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let engine_only = params.flag("engine_only")? == Some(true);
    params.end()?;
    let toolchain = workspace.toolchain();
    let cancel = &toolchain.cancel;
    let synced = if engine_only {
        let why = "The command was not given the engine with --godot";
        let engine = toolchain.godot.as_deref();
        let engine = engine.ok_or_else(|| Refusal::new(Code::NotFound, why))?;
        let root = state(workspace)?.join("build");
        going_on(workspace)?;
        studio::sync_catalog((&root, engine), None, cancel)
    } else {
        workspace.project()?;
        let making = admitted(workspace, Profile::Debug)?;
        going_on(workspace)?;
        let project = Some((making.warrant.as_ref(), workspace.folder()));
        let root = making.state.join("build");
        studio::sync_catalog((&root, &making.engine), project, cancel)
    };
    going_on(workspace)?;
    let synced = synced.map_err(|why| Refusal::new(Code::BuildFailed, why))?;
    let asked = if engine_only {
        "not_asked"
    } else {
        synced.project
    };
    let problems = synced.problems.iter().take(workspace.limits().items);
    let problems = problems.map(|held| text(held)).collect();
    let result = Vec::from([
        ("engine", text(&synced.engine)),
        ("classes", count(synced.classes)),
        ("project", text(asked)),
        ("problems", Json::List(problems)),
    ]);
    let failed = asked == "failed";
    Ok(Compiled::of(Verb::SyncCatalog, failed, result))
}
