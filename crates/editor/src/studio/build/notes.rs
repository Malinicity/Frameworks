//! What the files of the engine project say against the documents: a name or
//! a place that is not there is worth a warning, and stops no build.

use super::project::Folder;
use super::target::target_of;
use super::{Level, Line};
use compiler::Origin;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;
use visual::authoring::Authoring;
use visual::document::GraphId;
use visual::graph::{Literal, NodeId};

/// The actions every project of the engine has.
const BUILT_IN: &str = "ui_";

/// Where each file of the project is, by its identity.
struct Places {
    by_uid: BTreeMap<String, String>,
    /// A file whose form is not text, or that could not be read, has an
    /// identity this does not know.
    complete: bool,
}

impl Places {
    fn read(folder: &Folder, cancel: &AtomicBool) -> std::io::Result<Self> {
        let scenes = builder::Scenes::read(folder.path(), cancel)?;
        let imported = builder::imported(folder.path(), cancel)?;
        let assets = scenes.assets().into_iter().chain(imported);
        let named = assets.filter(|held| !held.uid.is_empty());
        Ok(Self {
            by_uid: named.map(|held| (held.uid, held.path)).collect(),
            complete: scenes.broken().is_empty() && !scenes.has_binary(),
        })
    }

    /// What is wrong with a reference to `uid` and `path`.
    fn trouble(&self, folder: &Folder, uid: &str, path: &str) -> Option<String> {
        let known = self.by_uid.get(uid);
        if let Some(now) = known.filter(|now| !path.is_empty() && now.as_str() != path) {
            return Some(
                [
                    "This reference names two files: ",
                    uid,
                    " is ",
                    now,
                    ", and its path is ",
                    path,
                    ". Choose it again.",
                ]
                .concat(),
            );
        }
        let inside = path.strip_prefix("res://");
        let there = inside.is_some_and(|inside| folder.path().join(inside).is_file());
        let nowhere = !there && known.is_none() && (path.is_empty() || inside.is_some());
        let sure = !path.is_empty() || self.complete;
        (nowhere && sure).then(|| {
            let name = if path.is_empty() { uid } else { path };
            ["The project has no ", name].concat()
        })
    }
}

fn at_node(authoring: &Authoring, (graph, node): (GraphId, NodeId)) -> Origin {
    Origin::node(authoring.id(), graph, node, &[])
}

/// A reference to a file: where it is written, what names the place inside of
/// a declaration, and the file by its identity and its path.
struct Named<'a> {
    origin: Origin,
    inside: String,
    uid: &'a str,
    path: &'a str,
}

/// Every reference to a file inside of `value`.
fn files(value: &Literal) -> Vec<(&str, &str)> {
    let mut found = Vec::new();
    let mut rest = Vec::from([value]);
    while let Some(value) = rest.pop() {
        match value {
            Literal::Stored { uid, path, .. } if !uid.is_empty() || !path.is_empty() => {
                found.push((&**uid, &**path));
            }
            Literal::Record { fields, .. } => rest.extend(fields.iter().map(|(_, held)| held)),
            Literal::List { items, .. } => rest.extend(items),
            Literal::Map { entries, .. } => rest.extend(entries.iter().map(|(_, held)| held)),
            _ => {}
        }
    }
    found
}

/// The references to files that the variables and tables of a document hold.
fn declared(authoring: &Authoring) -> impl Iterator<Item = Named<'_>> {
    let symbols = authoring.symbols();
    let variables = symbols.variables.iter();
    let variables = variables.map(|held| (held.id, String::new(), &held.default));
    let rows = symbols.contents.iter().flat_map(|held| {
        let rows = held.table().into_iter().flat_map(|table| &table.rows);
        let place = |row: &str| ["Row ", row, " of ", &held.name, ": "].concat();
        rows.map(move |row| (held.id, place(&row.name), &row.value))
    });
    variables
        .chain(rows)
        .flat_map(move |(symbol, inside, value)| {
            let named = move |(uid, path)| Named {
                origin: Origin::declaration(authoring.id(), symbol),
                inside: inside.clone(),
                uid,
                path,
            };
            files(value).into_iter().map(named)
        })
}

/// The textures and themes that the controls of the widgets of a document show.
fn dressed(authoring: &Authoring) -> impl Iterator<Item = Named<'_>> {
    let contents = authoring.symbols().contents.iter();
    contents.flat_map(move |held| {
        let nodes = held.widget().into_iter().flat_map(|widget| &widget.nodes);
        nodes.flat_map(move |node| {
            let texture = node.texture.as_ref().map(|held| (&held.uid, &held.path));
            let theme = node.theme.as_ref().map(|held| (&held.uid, &held.path));
            let named = texture.into_iter().chain(theme);
            named.map(move |(uid, path)| Named {
                origin: Origin::declaration(authoring.id(), held.id),
                inside: ["Control ", &node.name, ": "].concat(),
                uid,
                path,
            })
        })
    })
}

/// The references to files that the graphs of a document write.
fn stored(authoring: &Authoring) -> impl Iterator<Item = Named<'_>> {
    let sessions = authoring.graphs();
    let sessions = sessions.filter_map(|(id, _)| Some((id, authoring.session(id)?)));
    sessions.flat_map(move |(id, session)| {
        session.graph().nodes().flat_map(move |node| {
            let named = move |(uid, path)| Named {
                origin: at_node(authoring, (id, node.id())),
                inside: String::new(),
                uid,
                path,
            };
            let values = node.values().flat_map(files);
            values.map(named)
        })
    })
}

/// The lines of the log that warn of what [`missing`] finds.
pub(super) fn notes<'a>(
    folder: &Folder,
    documents: impl Iterator<Item = &'a Authoring> + Clone,
    cancel: &AtomicBool,
) -> Vec<Line> {
    let found = missing(folder, documents, cancel).into_iter();
    found
        .map(|(origin, text)| Line {
            level: Level::Warning,
            text,
            target: origin.as_ref().and_then(target_of),
        })
        .collect()
}

/// What the documents name and the project does not have, with where each is
/// named. A project that cannot be read is told once.
pub(crate) fn missing<'a>(
    folder: &Folder,
    documents: impl Iterator<Item = &'a Authoring> + Clone,
    cancel: &AtomicBool,
) -> Vec<(Option<Origin>, String)> {
    let mut lines = Vec::new();
    let unread = |error: std::io::Error| {
        let why = ["The project could not be read: ", &error.to_string()].concat();
        (None, why)
    };
    let mut asked = documents
        .clone()
        .flat_map(|held| held.actions().into_iter().map(move |found| (held, found)))
        .filter(|(_, (_, name))| !name.starts_with(BUILT_IN))
        .peekable();
    if asked.peek().is_some() {
        match builder::actions(folder.path()) {
            Ok(known) => {
                let missing = asked.filter(|(_, (_, name))| !known.iter().any(|held| held == name));
                lines.extend(missing.map(|(held, (at, name))| {
                    let text = ["The project has no input action called ", name].concat();
                    (Some(at_node(held, at)), text)
                }));
            }
            Err(error) => lines.push(unread(error)),
        }
    }
    let mut references = documents
        .flat_map(|held| stored(held).chain(declared(held)).chain(dressed(held)))
        .peekable();
    if references.peek().is_some() {
        match Places::read(folder, cancel) {
            Ok(places) => lines.extend(references.filter_map(|held| {
                let trouble = places.trouble(folder, held.uid, held.path)?;
                Some((Some(held.origin), [held.inside, trouble].concat()))
            })),
            Err(error) => lines.push(unread(error)),
        }
    }
    lines
}

#[cfg(test)]
mod tests;
