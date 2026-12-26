//! Editing a project: one document per request, its edits done in memory by
//! the document's own commands, and written by the editor's writer only when
//! every one of them was done. Nothing of the project runs.

mod batch;
mod declare;
mod graphs;
mod imports;
mod members;
mod nodes;
mod report;
mod restore;
mod set;
mod signature;
mod symbols;
mod write;

use super::access::Workspace;
use super::contract::{Code, DocumentStamp, Refusal, Revision, Verb, identity, object, text};
use super::params::Params;
use super::project::{read_document, spelled};
use super::query::restore;
use crate::storage::{self, Base, Expect};
use crate::studio::class_name;
use batch::Batch;
pub(super) use batch::refused;
use builder::Json;
pub(super) use report::difference;
pub(super) use set::edit_set;
use std::path::{Path, PathBuf};
use visual::authoring::{Authoring, HISTORY_RESERVE, NODE_RESERVE, Refactor};
use visual::document::{DocumentData, DocumentId, encode};
use visual::graph::Session;
use visual::semantic::Settings;

/// The graph a new document starts with, unless another name is asked for.
const FIRST_GRAPH: &str = "Event Graph";

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Edited {
    pub(crate) verb: Verb,
    path: String,
    id: DocumentId,
    /// What the file held before, when there was one.
    previous: Option<Revision>,
    /// What the file holds now, when there is one.
    revision: Option<Revision>,
    written: bool,
    /// What was made, what differs and what is wrong with the outcome.
    report: Vec<(String, Json)>,
}

impl Edited {
    pub(crate) fn json(&self) -> Json {
        let revision = |held: Option<Revision>| held.map_or(Json::Null, Revision::json);
        let [path, document, held] = [
            ("path", text(&self.path)),
            ("document", identity(self.id)),
            ("revision", revision(self.revision)),
        ];
        let mut members = Vec::from([
            (String::from("document"), object([path, document, held])),
            (String::from("previous"), revision(self.previous)),
            (String::from("written"), Json::Bool(self.written)),
        ]);
        members.extend(self.report.iter().cloned());
        Json::Object(members)
    }
}

fn no_change(error: visual::document::FormatError) -> Refusal {
    Refusal::new(Code::EditRefused, error.problem.message())
}

/// The text of what an edit came to, as the editor would write it.
fn written_text(workspace: &Workspace, data: &DocumentData) -> Result<String, Refusal> {
    let held = encode(data).map_err(no_change)?;
    if held.len() as u64 > workspace.limits().document {
        let why = "The document would be over the limit";
        return Err(Refusal::new(Code::PayloadTooLarge, why));
    }
    Ok(held)
}

/// Where `relative` is written, and how answers spell it.
fn destination(workspace: &Workspace, relative: &str) -> Result<(PathBuf, String), Refusal> {
    let path = workspace.locate_for_edit(relative)?;
    let path = storage::resolve(&path).map_err(|error| write::failed(relative, error))?;
    let named = spelled(Path::new(relative)).ok_or_else(|| {
        let why = "The name of the file is not text";
        Refusal::new(Code::Unreadable, why)
    })?;
    Ok((path, named))
}

/// Give a new document the class for its functions that the editor gives one
/// that enters a project: named like its file.
fn name_library(held: &mut Authoring, path: &Path) -> Result<(), Refusal> {
    let Some(stem) = path.file_stem() else {
        return Ok(());
    };
    let settings = Settings {
        library: Some(class_name(&stem.to_string_lossy()).into()),
        ..held.symbols().settings.clone()
    };
    let plan = held.plan(&Refactor::Configure(settings));
    let named = plan.and_then(|plan| held.commit(plan));
    named.map(drop).map_err(batch::refused)
}

/// Make a document of one empty graph, where there is no file yet.
pub(crate) fn create(workspace: &Workspace, mut params: Params) -> Result<Edited, Refusal> {
    let relative = params.text("path")?;
    let graph = params.optional_text("graph")?;
    let dry_run = params.flag("dry_run")? == Some(true);
    params.end()?;
    let (path, named) = destination(workspace, &relative)?;
    let extension = path.extension();
    let document = extension.is_some_and(|held| held.eq_ignore_ascii_case(storage::EXTENSION));
    let file = path.file_name().and_then(|name| name.to_str());
    if !document || !file.is_some_and(storage::creatable) {
        let why = "A document is a file with the extension fwdoc";
        return Err(Refusal::new(Code::EditRefused, why));
    }
    if path.exists() {
        let message = [&named, " is already there"].concat();
        return Err(Refusal::new(Code::AlreadyExists, message));
    }
    let id = storage::new_identity();
    let graph = match graph {
        Some(named) => named,
        None => String::from(FIRST_GRAPH),
    };
    let session = Session::new(NODE_RESERVE, HISTORY_RESERVE)
        .map_err(|error| Refusal::new(Code::EditRefused, error.message()))?;
    let mut held = Authoring::new(id, [(graph.into_boxed_str(), session)])
        .map_err(|error| Refusal::new(Code::EditRefused, error.message()))?;
    name_library(&mut held, &path)?;
    let data = held
        .snapshot()
        .map_err(|error| Refusal::new(Code::EditRefused, error.message()))?;
    let bytes = written_text(workspace, &data)?;
    let before = DocumentData::new(id, Vec::new());
    let stamp = report::stamp(id, &named, Base::of(&[]));
    let mut report = report::outcome(workspace, &stamp, &before, &held, &[])?;
    let mut revision = None;
    if !dry_run {
        let warning = write::publish(&path, &named, bytes.as_bytes(), Expect::Absent)?;
        report.extend(warning);
        revision = Some(Revision(Base::of(bytes.as_bytes())));
    }
    Ok(Edited {
        verb: Verb::CreateDocument,
        path: named,
        id,
        previous: None,
        revision,
        written: !dry_run,
        report,
    })
}

/// What a request says to do to one document.
struct Order {
    relative: String,
    expected: Revision,
    edits: Vec<Json>,
}

impl Order {
    fn read(params: &mut Params) -> Result<Self, Refusal> {
        let relative = params.text("path")?;
        let expected = params.revision()?;
        let expected = expected.ok_or_else(|| {
            let why = "An edit states the revision it expects the document to be at";
            Refusal::new(Code::Malformed, why)
        })?;
        let edits = params.list("edits")?;
        Ok(Self {
            relative,
            expected,
            edits,
        })
    }
}

/// A document with its edits done in memory, not yet written.
struct Prepared {
    path: PathBuf,
    stamp: DocumentStamp,
    before: Box<DocumentData>,
    held: Authoring,
    after: DocumentData,
    bytes: String,
    /// What the steps made and took away.
    steps: [(String, Json); 2],
}

/// Do every edit of `order` on its document at the revision it expects.
fn prepare(workspace: &Workspace, order: Order, confirmed: bool) -> Result<Prepared, Refusal> {
    let Order {
        relative,
        expected,
        edits,
    } = order;
    if edits.is_empty() {
        return Err(Refusal::new(Code::Malformed, "There are no edits"));
    }
    if edits.len() > workspace.limits().items {
        let why = "There are more edits than one batch takes";
        return Err(Refusal::new(Code::PayloadTooLarge, why));
    }
    let (path, _) = destination(workspace, &relative)?;
    let (stamp, data) = read_document(workspace, &relative)?;
    stamp.expect(expected)?;
    let document = restore(&stamp.path, &data)?;
    let mut batch = Batch::new(document, confirmed, workspace, &stamp);
    for (index, held) in edits.into_iter().enumerate() {
        batch.apply(index, held)?;
    }
    let after = batch
        .held
        .snapshot()
        .map_err(|error| Refusal::new(Code::EditRefused, error.message()))?;
    let bytes = written_text(workspace, &after)?;
    let steps = report::batch(&batch);
    let held = batch.held;
    Ok(Prepared {
        path,
        stamp,
        before: data,
        held,
        after,
        bytes,
        steps,
    })
}

impl Prepared {
    /// What a receipt says of the outcome before it is written, judged against
    /// the other documents of the same save as they are to be.
    fn report(
        &self,
        workspace: &Workspace,
        pending: &[&DocumentData],
    ) -> Result<Vec<(String, Json)>, Refusal> {
        let (stamp, held) = (&self.stamp, &self.held);
        let mut report = report::outcome(workspace, stamp, &self.before, held, pending)?;
        report.extend(self.steps.iter().cloned());
        let older = write::needs_upgrade(&self.path, stamp, self.after.schema());
        report.push((String::from("needs_upgrade"), Json::Bool(older)));
        Ok(report)
    }

    /// The receipt, of the revision that was written when it was.
    fn receipt(
        self,
        workspace: &Workspace,
        mut report: Vec<(String, Json)>,
        written: Option<Base>,
    ) -> Edited {
        let mut revision = self.stamp.revision;
        if let Some(base) = written {
            revision = Revision(base);
            let undo = report::undo(workspace, &self.stamp.path, revision, &self.before);
            report.push((String::from("undo"), undo));
        }
        Edited {
            verb: Verb::EditDocument,
            path: self.stamp.path,
            id: self.stamp.id,
            previous: Some(self.stamp.revision),
            revision: Some(revision),
            written: written.is_some(),
            report,
        }
    }
}

/// Do every edit of one request on the document at the revision it expects.
pub(crate) fn edit(workspace: &Workspace, mut params: Params) -> Result<Edited, Refusal> {
    let order = Order::read(&mut params)?;
    let dry_run = params.flag("dry_run")? == Some(true);
    let confirmed = params.flag("confirm")? == Some(true);
    let upgrade = params.flag("upgrade")? == Some(true);
    params.end()?;
    // A dry run tells what would be taken away instead of asking first.
    let prepared = prepare(workspace, order, confirmed || dry_run)?;
    let mut report = prepared.report(workspace, &[])?;
    let mut written = None;
    if !dry_run {
        let (path, stamp) = (&prepared.path, &prepared.stamp);
        write::admit_format(path, stamp, prepared.after.schema(), upgrade)?;
        let bytes = prepared.bytes.as_bytes();
        let expect = Expect::Matches(stamp.revision.0);
        report.extend(write::publish(path, &stamp.path, bytes, expect)?);
        written = Some(Base::of(bytes));
    }
    Ok(prepared.receipt(workspace, report, written))
}
