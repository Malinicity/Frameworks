//! Reading a project: its manifest and its documents, found and loaded as the
//! editor finds and loads them. Nothing of it runs and nothing is written.

use super::access::Workspace;
use super::contract::{Code, DocumentStamp, Refusal, Revision, number, object, text};
use super::query::restore;
use crate::storage::{self, Disk, StoreError, manifest};
use builder::Json;
use compiler::Reason;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use visual::authoring::Authoring;
use visual::document::DocumentData;

/// A document that was listed: what it is, or why it could not be read.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Listed {
    pub(crate) path: String,
    pub(crate) read: Result<DocumentStamp, Refusal>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Project {
    pub(crate) root: String,
    /// The file name of the manifest, when the project has one.
    pub(crate) manifest: Option<String>,
    /// The startup document the manifest names.
    pub(crate) entry: Option<String>,
    pub(crate) documents: Vec<Listed>,
}

impl Listed {
    pub(crate) fn json(&self) -> Json {
        match &self.read {
            Ok(stamp) => stamp.json(),
            Err(why) => object([("path", text(&self.path)), ("refusal", why.json())]),
        }
    }
}

impl Project {
    pub(crate) fn json(&self) -> Json {
        let named = |held: &Option<String>| held.as_deref().map_or(Json::Null, text);
        let documents = self.documents.iter().map(Listed::json);
        object([
            ("root", text(&self.root)),
            ("manifest", named(&self.manifest)),
            ("entry", named(&self.entry)),
            ("count", number(self.documents.len() as u64)),
            ("documents", Json::List(documents.collect())),
        ])
    }
}

/// A path under the project as answers spell it.
pub(crate) fn spelled(relative: &Path) -> Option<String> {
    let names = relative.components().map(|part| part.as_os_str().to_str());
    Some(names.collect::<Option<Vec<_>>>()?.join("/"))
}

fn unreadable(path: &str, error: StoreError) -> Refusal {
    let message = [path, ": ", &error.said()].concat();
    let code = match error {
        StoreError::NotFound => Code::NotFound,
        StoreError::TooLarge => Code::PayloadTooLarge,
        _ => Code::Unreadable,
    };
    Refusal::new(code, message)
}

/// The document at `relative`, with the stamp an edit of it has to expect.
pub(crate) fn read_document(
    workspace: &Workspace,
    relative: &str,
) -> Result<(DocumentStamp, Box<DocumentData>), Refusal> {
    let path = workspace.locate(relative)?;
    let held = std::fs::metadata(&path);
    if held.is_ok_and(|held| held.len() > workspace.limits().document) {
        return Err(unreadable(relative, StoreError::TooLarge));
    }
    let loaded = storage::load(&Disk, &path).map_err(|error| unreadable(relative, error))?;
    let named = spelled(Path::new(relative)).ok_or_else(|| {
        let why = "The name of the file is not text";
        Refusal::new(Code::Unreadable, why)
    })?;
    let stamp = DocumentStamp {
        id: loaded.document.id,
        path: named,
        revision: Revision(loaded.base),
    };
    Ok((stamp, loaded.document))
}

/// The manifest of the project and the entry it names, when it has one.
fn manifest_of(root: &Path) -> Result<(Option<String>, Option<String>), Refusal> {
    let found = manifest::candidates(root)
        .map_err(|error| Refusal::new(Code::Unreadable, error.message()))?;
    let one = match found.as_slice() {
        [] => return Ok((None, None)),
        [one] => one,
        _ => {
            let why = "The folder holds more than one project file";
            return Err(Refusal::new(Code::NotAProject, why));
        }
    };
    let held = manifest::read(one.path())
        .map_err(|failure| Refusal::new(Code::Unreadable, failure.message()))?;
    let name = held.path().file_name().and_then(|name| name.to_str());
    Ok((name.map(str::to_owned), held.entry().and_then(spelled)))
}

/// The path of every document of the project, or why one has none to answer
/// with. More of them than one answer lists is refused.
pub(crate) fn documents(workspace: &Workspace) -> Result<Vec<Result<String, Listed>>, Refusal> {
    let folder = workspace.folder();
    let files = folder
        .files(&AtomicBool::new(false))
        .map_err(|why| Refusal::new(Code::Unreadable, why))?;
    if files.len() > workspace.limits().documents {
        let why = "The project has more documents than one answer lists";
        return Err(Refusal::new(Code::PayloadTooLarge, why));
    }
    let named = files.iter().map(|path| {
        let relative = path.strip_prefix(folder.path()).ok().and_then(spelled);
        relative.ok_or_else(|| {
            let why = Refusal::new(Code::Unreadable, "The name of the file is not text");
            Listed {
                path: storage::display(path),
                read: Err(why),
            }
        })
    });
    Ok(named.collect())
}

/// Refuse to go on with work that was cancelled.
pub(super) fn going_on(workspace: &Workspace) -> Result<(), Refusal> {
    if workspace.toolchain().cancel.load(Ordering::Acquire) {
        return Err(Refusal::new(Code::Cancelled, "The work was cancelled"));
    }
    Ok(())
}

/// Every document of the project. One that cannot be read refuses, as it stops
/// a build.
pub(super) fn whole(workspace: &Workspace) -> Result<Vec<Authoring>, Refusal> {
    let mut held: Vec<Authoring> = Vec::new();
    let mut paths: Vec<String> = Vec::new();
    for named in documents(workspace)? {
        going_on(workspace)?;
        let path = named.map_err(|listed| match listed.read {
            Err(why) => why,
            Ok(_) => Refusal::new(Code::Unreadable, listed.path),
        })?;
        let (stamp, data) = read_document(workspace, &path)?;
        let document = restore(&stamp.path, &data)?;
        let same = held.iter().zip(&paths);
        if let Some((_, first)) = { same }.find(|(other, _)| other.id() == document.id()) {
            return Err(repeated(first, &stamp.path));
        }
        held.push(document);
        paths.push(stamp.path);
    }
    refresh(&mut held)?;
    Ok(held)
}

/// Take again, in memory, the types, macros and tables that each document
/// borrows from another and that changed there, as the editor does when it
/// opens one. The files are left as they are.
fn refresh(held: &mut [Authoring]) -> Result<(), Refusal> {
    let loans = held
        .iter()
        .map(|document| document.stale_loans(|id| held.iter().find(|one| one.id() == id)));
    let loans: Vec<_> = loans.collect();
    for (document, loans) in held.iter_mut().zip(loans) {
        let taken = document.take_again(loans);
        taken.map_err(|error| Refusal::new(Code::EditRefused, error.message()))?;
    }
    Ok(())
}

/// The documents that were read, and those that could not be.
pub(super) type Loaded = (Vec<(DocumentStamp, Authoring)>, Vec<Listed>);

/// Every document that can be read, with its stamp, and those that could not:
/// for a question that says what it could not look at.
pub(super) fn loaded(workspace: &Workspace) -> Result<Loaded, Refusal> {
    let mut held: Vec<(DocumentStamp, Authoring)> = Vec::new();
    let mut unread = Vec::new();
    for named in documents(workspace)? {
        going_on(workspace)?;
        let path = match named {
            Ok(path) => path,
            Err(listed) => {
                unread.push(listed);
                continue;
            }
        };
        let read = read_document(workspace, &path).and_then(|(stamp, data)| {
            let document = restore(&stamp.path, &data)?;
            let same = held.iter().find(|(_, other)| other.id() == document.id());
            match same {
                Some((first, _)) => Err(repeated(&first.path, &stamp.path)),
                None => Ok((stamp, document)),
            }
        });
        match read {
            Ok(one) => held.push(one),
            Err(why) => unread.push(Listed {
                path,
                read: Err(why),
            }),
        }
    }
    Ok((held, unread))
}

/// The compiler refuses this too, but only the reader knows the files.
fn repeated(first: &str, second: &str) -> Refusal {
    let why = Reason::RepeatedDocument;
    let message = [why.id(), ": ", first, " and ", second, ". ", why.message()].concat();
    Refusal::new(Code::Unreadable, message)
}

pub(crate) fn describe(workspace: &Workspace) -> Result<Project, Refusal> {
    let folder = workspace.folder();
    let (manifest, entry) = manifest_of(folder.path())?;
    let documents = documents(workspace)?.into_iter().map(|named| match named {
        Ok(path) => {
            let read = read_document(workspace, &path).map(|(stamp, _)| stamp);
            Listed { path, read }
        }
        Err(listed) => listed,
    });
    Ok(Project {
        root: storage::display(folder.path()),
        manifest,
        entry,
        documents: documents.collect(),
    })
}
