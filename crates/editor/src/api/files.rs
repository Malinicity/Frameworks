//! Deleting and moving a document: from the revision it was read at, never one
//! another document needs, and with the project file kept right.

use super::access::Workspace;
use super::compile::Compiled;
use super::contract::{Code, DocumentStamp, Refusal, Revision, Verb, object, text};
use super::making::state;
use super::params::Params;
use super::project::{loaded, read_document, spelled};
use super::query::sources;
use crate::storage::{self, Disk, Expect, StoreError, manifest, nonce};
use crate::studio::named;
use builder::Json;
use std::fs;
use std::path::{Path, PathBuf};
use visual::authoring::Authoring;
use visual::authoring::uses::{Names, left_behind};
use visual::document::DocumentId;

fn failed(path: &str, error: &dyn std::fmt::Display) -> Refusal {
    let message = [path, ": ", &error.to_string()].concat();
    Refusal::new(Code::WriteFailed, message)
}

fn stored(path: &str, error: StoreError) -> Refusal {
    let code = match error {
        StoreError::Changed => Code::StaleRevision,
        StoreError::Exists => Code::AlreadyExists,
        _ => Code::WriteFailed,
    };
    Refusal::new(code, [path, ": ", &error.said()].concat())
}

/// A document that is about to change its place.
struct Source {
    path: PathBuf,
    stamp: DocumentStamp,
    bytes: Vec<u8>,
}

/// Where `relative` is, which has to be a document that may be written.
fn place(workspace: &Workspace, relative: &str) -> Result<(PathBuf, String), Refusal> {
    let path = workspace.locate_for_writing(relative)?;
    let path = storage::resolve(&path).map_err(|error| stored(relative, error))?;
    let document = path
        .extension()
        .is_some_and(|held| held.eq_ignore_ascii_case(storage::EXTENSION));
    let file = path.file_name().and_then(|name| name.to_str());
    let spelled = spelled(Path::new(relative));
    match spelled {
        Some(spelled) if document && file.is_some_and(storage::creatable) => Ok((path, spelled)),
        _ => {
            let why = "A document is a file with the extension fwdoc";
            Err(Refusal::new(Code::EditRefused, why))
        }
    }
}

fn source(workspace: &Workspace, relative: &str, expected: Revision) -> Result<Source, Refusal> {
    let (path, _) = place(workspace, relative)?;
    let (stamp, _) = read_document(workspace, relative)?;
    stamp.expect(expected)?;
    let bytes = fs::read(&path).map_err(|error| failed(&stamp.path, &error))?;
    // What is kept and moved is what the revision names.
    if Revision(storage::Base::of(&bytes)) != expected {
        let message = [&stamp.path, " changed while it was read"].concat();
        return Err(Refusal::new(Code::StaleRevision, message));
    }
    Ok(Source { path, stamp, bytes })
}

fn takes(held: &Authoring, from: DocumentId) -> bool {
    let symbols = held.symbols();
    let mut inherited = symbols.imports.iter().flat_map(|import| {
        let lineage = import.lineage.iter().chain(&import.implements);
        lineage.map(|origin| origin.document)
    });
    sources(symbols).any(|source| source == from) || inherited.any(|source| source == from)
}

/// The other documents that need `held`: those that take from it, when
/// `identity` counts, and those that name its file.
fn dependents(
    workspace: &Workspace,
    held: &DocumentStamp,
    identity: bool,
) -> Result<Vec<String>, Refusal> {
    let (documents, unread) = loaded(workspace)?;
    let other = |path: &str| path != held.path;
    if let Some(unread) = unread.iter().find(|listed| other(&listed.path)) {
        let message = [
            &unread.path,
            " cannot be read, so whether it needs ",
            &held.path,
            " cannot be told",
        ]
        .concat();
        return Err(Refusal::new(Code::Unreadable, message));
    }
    let file = ["res://", &held.path].concat();
    // Cells of tables call rows, classes and functions by name, not by identity.
    let mut naming = Vec::new();
    let target = documents.iter().find(|(stamp, _)| !other(&stamp.path));
    if let Some((_, target)) = target.filter(|_| identity) {
        let rest = documents.iter().filter(|(stamp, _)| other(&stamp.path));
        let (paths, rest): (Vec<_>, Vec<_>) = rest
            .map(|(stamp, document)| (stamp.path.as_str(), document))
            .unzip();
        let used = left_behind(&[Names::of(target)], &rest);
        let used = used.map_err(|why| Refusal::new(Code::EditRefused, why))?;
        let paths = used.iter().filter_map(|used| paths.get(used.document));
        naming.extend(paths.map(|path| String::from(*path)));
    }
    let needing = documents.into_iter().filter(|(stamp, document)| {
        other(&stamp.path)
            && ((identity && takes(document, held.id)) || !named(document, &file).is_empty())
    });
    let mut needing: Vec<String> = needing.map(|(stamp, _)| stamp.path).collect();
    needing.extend(naming);
    needing.sort();
    needing.dedup();
    Ok(needing)
}

fn refuse_dependents(held: &str, dependents: &[String]) -> Result<(), Refusal> {
    if dependents.is_empty() {
        return Ok(());
    }
    let message = [held, " is needed by ", &dependents.join(", ")].concat();
    Err(Refusal::new(Code::InUse, message))
}

/// The project file as it is to be, when the document is the one it starts at.
struct Entry {
    path: PathBuf,
    name: String,
    before: Vec<u8>,
    after: Vec<u8>,
}

impl Entry {
    /// `None` when the project file does not name `from`, or there is none.
    fn of(workspace: &Workspace, from: &str, to: Option<&str>) -> Result<Option<Self>, Refusal> {
        let root = workspace.folder().path();
        let found = manifest::candidates(root)
            .map_err(|error| Refusal::new(Code::Unreadable, error.message()))?;
        let one = match found.as_slice() {
            [] => return Ok(None),
            [one] => one,
            _ => {
                let why = "The folder holds more than one project file";
                return Err(Refusal::new(Code::NotAProject, why));
            }
        };
        let held = manifest::read(one.path())
            .map_err(|failure| Refusal::new(Code::Unreadable, failure.message()))?;
        let entry = held.entry().and_then(spelled);
        if entry.as_deref() != Some(from) {
            return Ok(None);
        }
        let name = held.path().file_name().and_then(|name| name.to_str());
        let name = String::from(name.map_or("the project file", |name| name));
        let after = manifest::encode(to.map(Path::new)).map_err(|_| {
            let why = "The project file cannot name the new path";
            Refusal::new(Code::EditRefused, why)
        })?;
        let before = fs::read(held.path()).map_err(|error| failed(&name, &error))?;
        Ok(Some(Self {
            path: held.path().to_path_buf(),
            name,
            before,
            after,
        }))
    }

    fn put(&self, over: &[u8], bytes: &[u8]) -> Result<(), Refusal> {
        let expect = Expect::Matches(storage::Base::of(over));
        let done = storage::publish(&Disk, &self.path, bytes, expect);
        done.map(drop)
            .map_err(|refused| stored(&self.name, refused.error))
    }

    fn json(&self, to: Option<&str>) -> Json {
        object([
            ("file", text(&self.name)),
            ("entry", to.map_or(Json::Null, text)),
        ])
    }
}

/// Write the project file and take the old file away, or leave both as they
/// were.
fn leave(source: &Source, entry: Option<&Entry>) -> Result<(), Refusal> {
    if let Some(entry) = entry {
        entry.put(&entry.before, &entry.after)?;
    }
    let same = fs::read(&source.path).is_ok_and(|held| held == source.bytes);
    let removed = if same {
        fs::remove_file(&source.path).map_err(|error| failed(&source.stamp.path, &error))
    } else {
        Err(stored(&source.stamp.path, StoreError::Changed))
    };
    if removed.is_err()
        && let Some(entry) = entry
    {
        entry.put(&entry.after, &entry.before)?;
    }
    removed
}

fn confirmed(confirm: bool) -> Result<(), Refusal> {
    if confirm {
        return Ok(());
    }
    let why = "This takes a file away: confirm says it may, dry_run what it would do";
    Err(Refusal::new(Code::ConfirmationRequired, why))
}

/// A removal asks no right of a read-only file, so it is refused here, as
/// replacing one is.
fn removable(source: &Source) -> Result<(), Refusal> {
    let path = &source.stamp.path;
    let found = fs::metadata(&source.path).map_err(|error| failed(path, &error))?;
    if found.permissions().readonly() {
        return Err(failed(path, &"the file is read-only"));
    }
    Ok(())
}

fn expected(params: &mut Params) -> Result<Revision, Refusal> {
    params.revision()?.ok_or_else(|| {
        let why = "The revision the document is expected to be at is missing";
        Refusal::new(Code::Malformed, why)
    })
}

/// `delete_document`. A copy of what it held stays in the editor's folder.
pub(super) fn delete(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let relative = params.text("path")?;
    let revision = expected(&mut params)?;
    let dry_run = params.flag("dry_run")? == Some(true);
    let confirm = params.flag("confirm")? == Some(true);
    params.end()?;
    let source = source(workspace, &relative, revision)?;
    let needing = dependents(workspace, &source.stamp, true)?;
    let entry = Entry::of(workspace, &source.stamp.path, None)?;
    let mut kept = Json::Null;
    if !dry_run {
        refuse_dependents(&source.stamp.path, &needing)?;
        confirmed(confirm)?;
        removable(&source)?;
        let folder = state(workspace)?.join("deleted");
        let name = source.path.file_name().and_then(|name| name.to_str());
        let name = name.map_or("document.fwdoc", |name| name);
        let copy = folder.join([&nonce().to_string(), "-", name].concat());
        fs::create_dir_all(&folder)
            .and_then(|()| fs::write(&copy, &source.bytes))
            .map_err(|error| failed(&source.stamp.path, &error))?;
        leave(&source, entry.as_ref())?;
        kept = Json::Text(storage::display(&copy));
    }
    let needing = needing.iter().map(|path| text(path)).collect();
    let result = Vec::from([
        ("document", source.stamp.json()),
        ("dependents", Json::List(needing)),
        (
            "manifest",
            entry.map_or(Json::Null, |entry| entry.json(None)),
        ),
        ("kept", kept),
        ("written", Json::Bool(!dry_run)),
    ]);
    Ok(Compiled::of(Verb::DeleteDocument, false, result))
}

/// `move_document`. Imports follow a document by its identity, so only what
/// names its file keeps it where it is.
pub(super) fn move_to(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let relative = params.text("path")?;
    let to = params.text("to")?;
    let revision = expected(&mut params)?;
    let dry_run = params.flag("dry_run")? == Some(true);
    let confirm = params.flag("confirm")? == Some(true);
    params.end()?;
    let source = source(workspace, &relative, revision)?;
    let (target, to) = place(workspace, &to)?;
    if target.exists() {
        let message = [&to, " is already there"].concat();
        return Err(Refusal::new(Code::AlreadyExists, message));
    }
    let needing = dependents(workspace, &source.stamp, false)?;
    let entry = Entry::of(workspace, &source.stamp.path, Some(&to))?;
    if !dry_run {
        refuse_dependents(&source.stamp.path, &needing)?;
        confirmed(confirm)?;
        removable(&source)?;
        storage::publish(&Disk, &target, &source.bytes, Expect::Absent)
            .map_err(|refused| stored(&to, refused.error))?;
        // The moved file keeps the permissions it had, as a replaced one does.
        let left = fs::metadata(&source.path)
            .and_then(|held| fs::set_permissions(&target, held.permissions()))
            .map_err(|error| failed(&to, &error))
            .and_then(|()| leave(&source, entry.as_ref()));
        if let Err(why) = left {
            // The copy is the only thing this made.
            fs::remove_file(&target).map_err(|error| failed(&to, &error))?;
            return Err(why);
        }
    }
    let needing = needing.iter().map(|path| text(path)).collect();
    let moved = DocumentStamp {
        path: to.clone(),
        ..source.stamp.clone()
    };
    let result = Vec::from([
        ("from", text(&source.stamp.path)),
        ("document", moved.json()),
        ("dependents", Json::List(needing)),
        (
            "manifest",
            entry.map_or(Json::Null, |entry| entry.json(Some(&to))),
        ),
        ("written", Json::Bool(!dry_run)),
    ]);
    Ok(Compiled::of(Verb::MoveDocument, false, result))
}
