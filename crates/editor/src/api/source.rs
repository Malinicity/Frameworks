//! Rust of the project: what the compiler generates from a document, which is
//! only read, and the handwritten modules, which may be written from the
//! revision they were read at.

use super::access::{Permission, Workspace};
use super::compile::{Compiled, program};
use super::contract::{Code, Refusal, Revision, Verb, object, text};
use super::params::{Params, wrong};
use super::project::{read_document, whole};
use crate::storage::{self, Base, Disk, Expect, StoreError};
use builder::Json;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};

const MODULES: &str = "rust_modules";

fn unreadable(path: &str, why: &dyn std::fmt::Display) -> Refusal {
    let message = [path, ": ", &why.to_string()].concat();
    Refusal::new(Code::Unreadable, message)
}

fn revision(bytes: &[u8]) -> Json {
    Revision(Base::of(bytes)).json()
}

/// Whether `relative` names a module file: under `rust_modules/`, every folder
/// and the file named with letters, digits and `_`, with the extension `rs`.
fn module(relative: &str) -> bool {
    let path = Path::new(relative);
    let mut names = Vec::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => names.push(name.to_str()),
            _ => return false,
        }
    }
    let word = |name: &str| {
        !name.is_empty()
            && name
                .chars()
                .all(|one| one.is_ascii_alphanumeric() || one == '_')
    };
    let [Some(first), folders @ .., Some(file)] = names.as_slice() else {
        return false;
    };
    *first == MODULES
        && folders.iter().all(|held| held.is_some_and(word))
        && file.strip_suffix(".rs").is_some_and(word)
}

fn outside(relative: &str) -> Refusal {
    let why = " is not a module file under rust_modules/, named with letters, digits and _";
    Refusal::new(Code::Protected, [relative, why].concat())
}

/// The bytes of a file of the project, within the limit of a document.
fn bytes(workspace: &Workspace, path: &Path, relative: &str) -> Result<Vec<u8>, Refusal> {
    let held = fs::metadata(path).map_err(|error| unreadable(relative, &error))?;
    if held.len() > workspace.limits().document {
        let why = [relative, " is over the limit"].concat();
        return Err(Refusal::new(Code::PayloadTooLarge, why));
    }
    fs::read(path).map_err(|error| unreadable(relative, &error))
}

/// Every module file, by its path in the project. Links are not followed.
fn modules(workspace: &Workspace) -> Result<Vec<String>, Refusal> {
    let root = workspace.folder().path();
    let mut found = BTreeSet::new();
    let mut folders = Vec::from([String::from(MODULES)]);
    while let Some(folder) = folders.pop() {
        let entries = match fs::read_dir(root.join(&folder)) {
            Ok(entries) => entries,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(unreadable(&folder, &error)),
        };
        for entry in entries {
            let entry = entry.map_err(|error| unreadable(&folder, &error))?;
            let kind = entry.file_type();
            let kind = kind.map_err(|error| unreadable(&folder, &error))?;
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            let path = [&folder, "/", name].concat();
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() && module(&path) {
                found.insert(path);
            }
            if found.len() + folders.len() > workspace.limits().documents {
                let why = "The folder of modules holds too much";
                return Err(Refusal::new(Code::PayloadTooLarge, why));
            }
        }
    }
    Ok(found.into_iter().collect())
}

fn listed(workspace: &Workspace) -> Result<Compiled, Refusal> {
    let mut held = Vec::new();
    for path in modules(workspace)? {
        let located = workspace.locate(&path)?;
        let read = bytes(workspace, &located, &path)?;
        held.push(object([
            ("path", text(&path)),
            ("revision", revision(&read)),
        ]));
    }
    let result = Vec::from([("modules", Json::List(held))]);
    Ok(Compiled::of(Verb::ReadSource, false, result))
}

/// The generated files that hold code of the document at `relative`.
fn generated(workspace: &Workspace, relative: &str) -> Result<Compiled, Refusal> {
    workspace.require(Permission::Compile)?;
    let (stamp, _) = read_document(workspace, relative)?;
    let held = whole(workspace)?;
    let program = program(workspace, &held, false)?;
    let mut files = Vec::new();
    if let Some(made) = program.generated.as_ref() {
        let id = stamp.id.number();
        let spans = made.map.spans.iter();
        let holding: BTreeSet<usize> = spans
            .filter(|span| {
                let origin = made.map.sites.get(span.site);
                origin.is_some_and(|origin| origin.document() == id)
            })
            .filter_map(|span| usize::try_from(span.file).ok())
            .collect();
        for file in holding.iter().filter_map(|at| made.files.get(*at)) {
            files.push(object([
                ("path", text(&file.path)),
                ("revision", revision(file.text.as_bytes())),
                ("text", text(&file.text)),
            ]));
        }
    }
    let failed = program.generated.is_none();
    let result = Vec::from([
        ("document", stamp.json()),
        ("compiles", Json::Bool(!failed)),
        ("refusals", Json::List(program.refusals)),
        ("files", Json::List(files)),
    ]);
    Ok(Compiled::of(Verb::ReadSource, failed, result))
}

/// `read_source`. Without a path it lists the handwritten modules.
pub(super) fn read(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let relative = params.optional_text("path")?;
    params.end()?;
    let Some(relative) = relative else {
        return listed(workspace);
    };
    let document = Path::new(&relative)
        .extension()
        .is_some_and(|held| held.eq_ignore_ascii_case(storage::EXTENSION));
    if document {
        return generated(workspace, &relative);
    }
    if !module(&relative) {
        return Err(outside(&relative));
    }
    let path = workspace.locate(&relative)?;
    let read = bytes(workspace, &path, &relative)?;
    let revised = revision(&read);
    let read = String::from_utf8(read).map_err(|error| unreadable(&relative, &error))?;
    let result = Vec::from([
        ("path", text(&relative)),
        ("revision", revised),
        ("text", text(&read)),
    ]);
    Ok(Compiled::of(Verb::ReadSource, false, result))
}

/// Where the module is to be written, and what it holds now.
fn target(workspace: &Workspace, relative: &str) -> Result<(PathBuf, Option<Vec<u8>>), Refusal> {
    if !module(relative) {
        return Err(outside(relative));
    }
    let path = workspace.locate_for_writing(relative)?;
    let there = path
        .try_exists()
        .map_err(|error| unreadable(relative, &error))?;
    let held = there.then(|| bytes(workspace, &path, relative));
    Ok((path, held.transpose()?))
}

/// `write_source`. A file that is there takes its revision and `confirm`.
pub(super) fn write(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let relative = params.text("path")?;
    let written = params.text("text")?;
    let expected = params.revision()?;
    let dry_run = params.flag("dry_run")? == Some(true);
    let confirm = params.flag("confirm")? == Some(true);
    params.end()?;
    if written.len() as u64 > workspace.limits().document {
        return Err(wrong("text", "within the limit of a document"));
    }
    let (path, held) = target(workspace, &relative)?;
    let expect = match (&held, expected) {
        (Some(held), Some(expected)) if Revision(Base::of(held)) == expected => {
            Expect::Matches(expected.0)
        }
        (None, None) => Expect::Absent,
        (Some(_), None) => {
            let why = [&relative, " is there: state the revision it was read at"].concat();
            return Err(Refusal::new(Code::AlreadyExists, why));
        }
        _ => {
            let why = [&relative, " is not at the revision that was expected"].concat();
            return Err(Refusal::new(Code::StaleRevision, why));
        }
    };
    if !dry_run {
        if held.is_some() && !confirm {
            let why = "This replaces a file: confirm says it may, dry_run what it would do";
            return Err(Refusal::new(Code::ConfirmationRequired, why));
        }
        let failed = |why: &dyn std::fmt::Display| {
            let message = [&relative, ": ", &why.to_string()].concat();
            Refusal::new(Code::WriteFailed, message)
        };
        if let Some(folder) = path.parent() {
            fs::create_dir_all(folder).map_err(|error| failed(&error))?;
        }
        let done = storage::publish(&Disk, &path, written.as_bytes(), expect);
        done.map_err(|refused| match refused.error {
            StoreError::Changed | StoreError::Exists => {
                let why = [&relative, " changed while it was written"].concat();
                Refusal::new(Code::StaleRevision, why)
            }
            other => failed(&other.said()),
        })?;
    }
    let result = Vec::from([
        ("path", text(&relative)),
        ("revision", revision(written.as_bytes())),
        ("replaced", Json::Bool(held.is_some())),
        ("written", Json::Bool(!dry_run)),
    ]);
    Ok(Compiled::of(Verb::WriteSource, false, result))
}
