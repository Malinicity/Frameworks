//! The machine interface of the editor: versioned requests and typed answers
//! over its own use cases. The command line is one adapter of it, and a server
//! of another protocol is to be another: neither reads, edits or builds by
//! itself.

mod access;
mod across;
mod asset_files;
mod catalog;
mod check;
mod cli;
mod compile;
mod contract;
mod diff;
mod driven;
mod edit;
mod export;
mod files;
mod graph;
mod importing;
mod input;
mod making;
mod manifests;
mod params;
mod play;
mod playtest;
mod project;
mod query;
mod recover;
mod refusal;
mod scene;
mod scene_create;
mod scene_edits;
mod source;
mod sync;
mod testing;
#[cfg(test)]
mod tests;
mod tools;
mod verb;
mod workshop;

#[cfg(test)]
pub(crate) use access::Toolchain;
pub(crate) use access::{Permission, Permissions, Workspace};
pub(crate) use cli::{USAGE, asked, run};
pub(crate) use contract::{VERSION, Verb, members, number, object, text};
pub(crate) use graph::{DEPTH, HOPS};
pub(crate) use play::{POINTS, SECONDS};

use contract::{Receipt, Refusal, Request, Response};
use params::Params;
use query::Ask;

/// Do what one request asks in `workspace`. The permission of its verb is asked
/// before anything is looked at.
pub(crate) fn answer(workspace: &Workspace, request: &[u8]) -> Response {
    match Request::read(request, workspace.limits()) {
        Ok(request) => Response {
            outcome: done(workspace, &request),
            id: Some(request.id),
        },
        Err((id, why)) => Response {
            id,
            outcome: Err(why),
        },
    }
}

fn done(workspace: &Workspace, request: &Request) -> Result<Receipt, Refusal> {
    for needed in request.verb.permissions() {
        workspace.require(*needed)?;
    }
    // Every parameter is read before anything of the project is.
    let mut params = Params::of(request);
    let most = workspace.limits().items;
    let ask = match request.verb {
        Verb::DescribeProject => {
            params.end()?;
            return project::describe(workspace).map(Receipt::Project);
        }
        Verb::ListGraphs => Ask::Graphs(params.window(most)?),
        Verb::ListSymbols => Ask::Symbols(params.window(most)?),
        Verb::ListNodes => Ask::Nodes(params.graph()?, params.window(most)?),
        Verb::ListNodeKinds => Ask::Kinds(params.graph()?, params.window(most)?),
        Verb::ListCatalog => return catalog::list(workspace, params).map(Receipt::Compiled),
        Verb::DescribeCatalog => {
            return catalog::describe(workspace, params).map(Receipt::Compiled);
        }
        Verb::Diff => return diff::diff(workspace, params).map(Receipt::Compiled),
        Verb::ListPins => Ask::Pins(params.graph()?, params.node()?, params.window(most)?),
        Verb::ListEdges => Ask::Edges(params.graph()?, params.window(most)?),
        Verb::DescribeNode => Ask::Node(params.graph()?, params.number("node")?),
        Verb::DescribeSymbol => Ask::Symbol(params.symbol()?),
        Verb::FindReferences => Ask::References(params.symbol()?, params.window(most)?),
        Verb::SearchProject => return graph::search(workspace, params).map(Receipt::Compiled),
        Verb::TraceImpact => return graph::trace(workspace, params).map(Receipt::Compiled),
        Verb::FindPath => return graph::path(workspace, params).map(Receipt::Compiled),
        Verb::EditDocuments => return edit::edit_set(workspace, params).map(Receipt::Compiled),
        Verb::Recover => return recover::recover(workspace, params).map(Receipt::Compiled),
        Verb::DeleteDocument => return files::delete(workspace, params).map(Receipt::Compiled),
        Verb::MoveDocument => return files::move_to(workspace, params).map(Receipt::Compiled),
        Verb::RunGame => return play::run(workspace, params).map(Receipt::Compiled),
        Verb::DebugGame => return play::debug(workspace, params).map(Receipt::Compiled),
        Verb::SyncCatalog => return sync::sync(workspace, params).map(Receipt::Compiled),
        Verb::ReadSource => return source::read(workspace, params).map(Receipt::Compiled),
        Verb::WriteSource => return source::write(workspace, params).map(Receipt::Compiled),
        Verb::ReadSettings => return workshop::settings(workspace, params).map(Receipt::Compiled),
        Verb::ChangeSettings => return workshop::change(workspace, params).map(Receipt::Compiled),
        Verb::CreateProject => return workshop::create(workspace, params).map(Receipt::Compiled),
        Verb::ListAssets => return workshop::assets(workspace, params).map(Receipt::Compiled),
        Verb::ReadDrafts => return workshop::drafts(workspace, params).map(Receipt::Compiled),
        Verb::ReadDiagnostics => Ask::Diagnostics(params.window(most)?),
        Verb::Validate => return check::validate(workspace, params).map(Receipt::Validated),
        Verb::CreateDocument => return edit::create(workspace, params).map(Receipt::Edited),
        Verb::EditDocument => return edit::edit(workspace, params).map(Receipt::Edited),
        Verb::Compile => return compile::compile(workspace, params).map(Receipt::Compiled),
        Verb::Build => return compile::build(workspace, params).map(Receipt::Compiled),
        Verb::Publish => return compile::publish(workspace, params).map(Receipt::Compiled),
        Verb::Export => return export::export(workspace, params).map(Receipt::Compiled),
        Verb::ListTools => return tools::list(workspace, params).map(Receipt::Compiled),
        Verb::RunTool => return tools::run(workspace, params).map(Receipt::Compiled),
        Verb::InspectScene => return scene::inspect(workspace, params).map(Receipt::Compiled),
        Verb::ComposeScene => return scene::compose(workspace, params).map(Receipt::Compiled),
        Verb::CreateScene => return scene_create::create(workspace, params).map(Receipt::Compiled),
        Verb::UndoScene => return scene::undo(workspace, params).map(Receipt::Compiled),
        Verb::ImportFile => return importing::bring(workspace, params).map(Receipt::Compiled),
        Verb::ReadImportOptions => {
            return importing::read(workspace, params).map(Receipt::Compiled);
        }
        Verb::ChangeImportOptions => {
            return importing::change(workspace, params).map(Receipt::Compiled);
        }
        Verb::RunTests => return testing::run(workspace, params).map(Receipt::Compiled),
        Verb::ListUnusedAssets => {
            return asset_files::unused(workspace, params).map(Receipt::Compiled);
        }
        Verb::DeleteAssets => {
            return asset_files::delete(workspace, params).map(Receipt::Compiled);
        }
    };
    let path = params.text("path")?;
    let expected = params.revision()?;
    params.end()?;
    query::answer(workspace, request.verb, &path, expected, ask).map(Receipt::Query)
}
