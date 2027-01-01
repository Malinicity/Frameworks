//! `import_file`, `read_import_options` and `change_import_options`: a file brought into the
//! project, what the engine's Import dock shows of one, and its Reimport.

use super::access::{Permission, Workspace};
use super::compile::Compiled;
use super::contract::{Code, Refusal, Revision, Verb, members, number, object, text};
use super::making::admitted;
use super::params::{Params, wrong};
use super::project::going_on;
use crate::storage::Base;
use builder::{ImportRecord, Json, Profile};
use std::io;
use std::path::Path;

fn refused(error: io::Error) -> Refusal {
    let code = match error.kind() {
        io::ErrorKind::NotFound => Code::NotFound,
        io::ErrorKind::InvalidInput => Code::EditRefused,
        _ => Code::WriteFailed,
    };
    Refusal::new(code, error.to_string())
}

fn held(workspace: &Workspace, path: &str) -> Result<Option<ImportRecord>, Refusal> {
    builder::import_record(workspace.folder().path(), path).map_err(refused)
}

fn unimported() -> Refusal {
    let why = "The file was never imported: change_import_options imports it first";
    Refusal::new(Code::NotFound, why)
}

fn shown(path: &str, record: &ImportRecord) -> Vec<(&'static str, Json)> {
    let options = record.options.iter().map(|option| {
        let value = match builder::parse_json(&option.value) {
            Some(value) => value,
            None => text(&option.value),
        };
        let choices = option.choices.iter().map(|held| text(held)).collect();
        object([
            ("name", text(&option.name)),
            ("value", value),
            ("choices", Json::List(choices)),
        ])
    });
    let extracted = record.extracted.iter().map(|held| text(held)).collect();
    Vec::from([
        ("path", text(path)),
        ("revision", Revision(Base::of(&record.bytes)).json()),
        ("importer", text(&record.importer)),
        ("options", Json::List(options.collect())),
        ("extracted", Json::List(extracted)),
    ])
}

/// `read_import_options`: the options of one file, and the pictures extracted from it.
pub(super) fn read(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let path = params.text("path")?;
    params.end()?;
    going_on(workspace)?;
    let record = held(workspace, &path)?.ok_or_else(unimported)?;
    let result = shown(&path, &record);
    Ok(Compiled::of(Verb::ReadImportOptions, false, result))
}

/// `import_file`: put a media file from anywhere on the disk in the project and have the
/// engine import it, or with `dry_run` only say what would be written. A video has no
/// importer.
pub(super) fn bring(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let source = params.text("source")?;
    let path = params.text("path")?;
    let expected = params.revision()?;
    let dry_run = params.flag("dry_run")? == Some(true);
    let confirm = params.flag("confirm")? == Some(true);
    params.end()?;
    // One that is not a `res://` path is refused with the rest by `arrival`.
    let inside = path
        .strip_prefix("res://")
        .map_or(path.as_str(), |rest| rest);
    workspace.locate_for_writing(inside)?;
    going_on(workspace)?;
    let root = workspace.folder().path();
    let coming = builder::arrival(root, Path::new(&source), &path).map_err(refused)?;
    let held = coming.held().map(|held| Revision(Base::of(held)));
    match (held, expected) {
        (Some(held), Some(expected)) if held == expected => {}
        (None, None) => {}
        // A dry run is how the revision of what is there is learnt.
        (Some(_), None) if dry_run => {}
        (Some(_), None) => {
            let why = [&path, " is there: dry_run answers the revision it replaces"].concat();
            return Err(Refusal::new(Code::AlreadyExists, why));
        }
        _ => {
            let why = [&path, " is not at the revision that was expected"].concat();
            return Err(Refusal::new(Code::StaleRevision, why));
        }
    }
    let importer = if dry_run {
        Json::Null
    } else {
        if held.is_some() && !confirm {
            let why = "This replaces a file: confirm says it may, dry_run what it would do";
            return Err(Refusal::new(Code::ConfirmationRequired, why));
        }
        let making = admitted(workspace, Profile::Debug)?;
        let cancel = &workspace.toolchain().cancel;
        let record = builder::bring(&making.engine, &coming, cancel).map_err(refused)?;
        record.map_or(Json::Null, |record| text(&record.importer))
    };
    let result = Vec::from([
        ("path", text(&path)),
        ("bytes", number(coming.bytes().len() as u64)),
        ("revision", Revision(Base::of(coming.bytes())).json()),
        ("replaced", Json::Bool(held.is_some())),
        ("replaces", held.map_or(Json::Null, |held| held.json())),
        ("written", Json::Bool(!dry_run)),
        ("importer", importer),
    ]);
    Ok(Compiled::of(Verb::ImportFile, false, result))
}

/// `change_import_options`: write the options and import the file again with the engine, or
/// with `dry_run` only say what would be written.
pub(super) fn change(workspace: &Workspace, mut params: Params) -> Result<Compiled, Refusal> {
    let path = params.text("path")?;
    let expected = params.revision()?;
    let dry_run = params.flag("dry_run")? == Some(true);
    let asked = params.take("options");
    let asked = asked.ok_or_else(|| wrong("options", "the options to set, by name"))?;
    let asked = members(asked)?;
    params.end()?;
    let relative = path.trim_start_matches("res://");
    workspace.locate_for_writing(relative)?;
    going_on(workspace)?;
    let root = workspace.folder().path();
    let mut record = held(workspace, &path)?;
    let seen = record.as_ref().map(|held| Revision(Base::of(&held.bytes)));
    if expected.is_some() && expected != seen {
        let why = "The import record changed since the revision that was expected";
        return Err(Refusal::new(Code::StaleRevision, why));
    }
    let making = if dry_run {
        None
    } else {
        workspace.require(Permission::Execute)?;
        Some(admitted(workspace, Profile::Debug)?)
    };
    let cancel = &workspace.toolchain().cancel;
    if record.is_none()
        && let Some(making) = &making
    {
        // A change that cannot be made is refused before the project is imported.
        let made = builder::record_to_change(&making.engine, root, &path, &asked, cancel);
        record = made.map_err(refused)?;
    }
    let record = record.ok_or_else(unimported)?;
    let after = builder::with_import_options(&record, &asked).map_err(refused)?;
    let changed = after != record.bytes;
    let mut written = false;
    if let Some(making) = &making
        && changed
    {
        let bytes = (record.bytes.as_slice(), after.as_slice());
        builder::reimport(&making.engine, root, &path, bytes, cancel).map_err(refused)?;
        written = true;
    }
    let now = if written {
        held(workspace, &path)?.ok_or_else(unimported)?
    } else if dry_run {
        // The options as they would be written; the revision stays that of the record there is.
        let options = builder::record_options(&after).map_err(refused)?;
        ImportRecord { options, ..record }
    } else {
        record
    };
    let mut result = shown(&path, &now);
    result.extend([
        ("changed", Json::Bool(changed)),
        ("written", Json::Bool(written)),
    ]);
    Ok(Compiled::of(Verb::ChangeImportOptions, false, result))
}
