//! The projects the tests of renaming and deleting are made of, and a session on one.

use super::super::{Outcome, open};
use crate::api::access::{Permission, Permissions, Toolchain, Workspace};
use crate::storage::tests::Scratch;
use builder::{Json, parse_json};
use std::error::Error;
use std::fs;
use visual::authoring::{Authoring, PortDraft, Refactor};
use visual::document::{DocumentId, encode};
use visual::graph::{Literal, Session, SymbolId};
use visual::semantic::{Act, Beat, Dialogue, Held, Row, Table, Then};

pub(in crate::api::tests) type Made<T> = Result<T, Box<dyn Error>>;

const EVERY: [Permission; 3] = [Permission::Read, Permission::Edit, Permission::Delete];

pub(in crate::api::tests) fn blank(id: u128) -> Made<Authoring> {
    let session = Session::new(64, 64).map_err(|error| error.message())?;
    let made = Authoring::new(DocumentId::new(id), [(Box::from("Main"), session)]);
    Ok(made.map_err(|error| error.message())?)
}

pub(in crate::api::tests) fn commit(
    held: &mut Authoring,
    refactor: &Refactor,
) -> Made<Option<SymbolId>> {
    let plan = held.plan(refactor).map_err(|error| error.message())?;
    Ok(held.commit(plan).map_err(|error| error.message())?.symbol)
}

pub(in crate::api::tests) fn declare(held: &mut Authoring, refactor: &Refactor) -> Made<SymbolId> {
    Ok(commit(held, refactor)?.ok_or("nothing declared")?)
}

pub(in crate::api::tests) fn save(scratch: &Scratch, name: &str, held: &Authoring) -> Outcome {
    let data = held.snapshot().map_err(|error| error.message())?;
    let written = encode(&data).map_err(|_| "not encoded")?;
    fs::write(scratch.file(name), written)?;
    Ok(())
}

/// A table of the structure `name` with these rows; the table is returned.
pub(in crate::api::tests) fn table(
    held: &mut Authoring,
    name: &str,
    rows: &[&str],
) -> Made<SymbolId> {
    let of = declare(held, &Refactor::CreateStructure)?;
    let named = String::from(name);
    commit(
        held,
        &Refactor::Rename {
            id: of,
            name: named,
        },
    )?;
    let field = PortDraft {
        id: None,
        name: String::from("Weight"),
        default: Literal::Integer(0),
    };
    let fields = Vec::from([field]);
    commit(held, &Refactor::SetFields { id: of, fields })?;
    let id = declare(held, &Refactor::CreateTable(of))?;
    let rows = rows.iter().map(|name| Row {
        name: (*name).into(),
        value: Literal::Record {
            of,
            fields: Box::default(),
        },
    });
    let what = Box::new(Held::Table(Table {
        of,
        rows: rows.collect(),
        source: Default::default(),
    }));
    commit(held, &Refactor::SetContent { id, what })?;
    Ok(id)
}

/// A dialogue that adds the tag `tag`.
pub(in crate::api::tests) fn talk(held: &mut Authoring, tag: &str) -> Made<SymbolId> {
    let id = declare(held, &Refactor::CreateDialogue)?;
    let beats = vec![Beat::Do {
        act: Act::AddTag(tag.into()),
        then: Then::End,
    }];
    let what = Box::new(Held::Dialogue(Dialogue { beats }));
    commit(held, &Refactor::SetContent { id, what })?;
    Ok(id)
}

pub(in crate::api::tests) struct Project {
    pub(in crate::api::tests) scratch: Scratch,
    _state: Scratch,
    pub(in crate::api::tests) workspace: Workspace,
}

impl Project {
    pub(in crate::api::tests) fn new() -> Made<Self> {
        let scratch = Scratch::new()?;
        fs::write(scratch.file("project.godot"), "config_version=5\n")?;
        let state = Scratch::new()?;
        let toolchain = Toolchain {
            state: Some(state.path().to_path_buf()),
            ..Toolchain::default()
        };
        let workspace = open(&scratch, Permissions::of(&EVERY))?.with(toolchain);
        Ok(Self {
            scratch,
            _state: state,
            workspace,
        })
    }

    pub(in crate::api::tests) fn answer(&self, verb: &str, params: &str) -> Made<Json> {
        let request = [
            r#"{"version":1,"id":"r","verb":""#,
            verb,
            r#"","params":"#,
            params,
            "}",
        ]
        .concat();
        let response = crate::api::answer(&self.workspace, request.as_bytes());
        let written = response.write(self.workspace.limits().response);
        Ok(parse_json(&written.text).ok_or("not JSON")?)
    }

    pub(in crate::api::tests) fn done(&self, verb: &str, params: &str) -> Made<Json> {
        let held = self.answer(verb, params)?;
        let result = held.get("receipt").and_then(|held| held.get("result"));
        let written = held.write().ok_or("not written")?;
        Ok(result.ok_or(written)?.clone())
    }

    /// The code and the message of the refusal.
    pub(in crate::api::tests) fn refused(
        &self,
        verb: &str,
        params: &str,
    ) -> Made<(String, String)> {
        let held = self.answer(verb, params)?;
        let refusal = held
            .get("refusal")
            .ok_or([verb, params, &held.write().ok_or("not written")?].join(" "))?;
        let said = |name| refusal.get(name).and_then(Json::text).map(String::from);
        Ok((
            said("code").ok_or("no code")?,
            said("message").ok_or("no message")?,
        ))
    }

    pub(in crate::api::tests) fn revision(&self, path: &str) -> Made<String> {
        let held = self.done("describe_project", "{}")?;
        let mut all = held.get("documents").ok_or("no documents")?.list().iter();
        let found = all.find(|held| held.get("path").and_then(Json::text) == Some(path));
        let revision = found.and_then(|held| held.get("revision"));
        Ok(revision.and_then(Json::write).ok_or("no revision")?)
    }

    /// The records of what `symbol` holds as data.
    pub(in crate::api::tests) fn records(&self, path: &str, symbol: SymbolId) -> Made<Vec<Json>> {
        let number = symbol.number().to_string();
        let params = [r#"{"path":""#, path, r#"","symbol":"#, &number, "}"].concat();
        let described = self.done("describe_symbol", &params)?;
        let found = described.get("definition").ok_or("no definition")?;
        Ok(found.get("records").ok_or("no records")?.list().to_vec())
    }

    pub(in crate::api::tests) fn texts(&self, names: &[&str]) -> Made<Vec<String>> {
        let read = names
            .iter()
            .map(|name| fs::read_to_string(self.scratch.file(name)));
        Ok(read.collect::<Result<_, _>>()?)
    }

    pub(in crate::api::tests) fn ran(&self, request: &Json) -> Made<Json> {
        let verb = request.get("verb").and_then(Json::text).ok_or("no verb")?;
        let params = request.get("params").and_then(Json::write);
        self.done(verb, &params.ok_or("no params")?)
    }
}
