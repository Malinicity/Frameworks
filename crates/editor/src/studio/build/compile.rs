//! From the documents of a request to the program they make.

use super::notes::notes;
use super::place::{machine_part_named, place};
use super::project::{Closed, Folder};
use super::target::target_of;
use super::worker::{Finished, Native};
use super::{Level, Line};
use crate::named::about;
use crate::studio::declare::{not_taken, still_held};
use crate::studio::reference::Shared;
use builder::Store;
use compiler::{Generated, Input, Origin, Reason, Refusals, Warning, compile};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use visual::authoring::Authoring;
use visual::catalog::Catalog;
use visual::document::{DocumentData, DocumentId};

#[cfg(test)]
mod tests;

/// An open document of a request, as it was when it was asked.
pub(in crate::studio) struct Open {
    pub(super) key: u64,
    pub(super) path: Option<PathBuf>,
    pub(super) name: String,
    pub(super) data: DocumentData,
}

/// What is compiled.
pub(super) struct Asked {
    /// The document it was asked from.
    pub(super) root: u64,
    pub(super) open: Vec<Open>,
    /// The project chosen in Settings.
    pub(super) folder: Option<Folder>,
    /// Whether the documents are those of that project.
    pub(super) whole: bool,
    /// What the engine offers, with what was last read of the project.
    pub(super) reference: Option<Shared>,
}

/// One document that takes part, and what to call it.
pub(super) struct Part {
    key: Option<u64>,
    pub(super) name: String,
    pub(super) authoring: Authoring,
}

/// Each document with what it holds of the others as they declare it now. No
/// file is written: a document that is not open takes it when it is opened.
/// What a document could not take stays stale, and is told.
fn refreshed(parts: &mut [Part]) -> Vec<Line> {
    let mut told = Vec::new();
    for at in 0..parts.len() {
        let Some(part) = parts.get(at) else {
            continue;
        };
        let open = |id: DocumentId| {
            let found = parts.iter().find(|part| part.authoring.id() == id);
            found.map(|part| &part.authoring)
        };
        let loans = part.authoring.stale_loans(open);
        // A file that keeps a column its lender removed is told, not only read past.
        let kept = part.authoring.removed_columns(open);
        told.extend(still_held(&part.name, &kept));
        let Some(part) = parts.get_mut(at) else {
            continue;
        };
        if let Err(error) = part.authoring.take_again(loans) {
            told.push(not_taken(&part.name, error));
        }
    }
    told
}

/// The documents a build was made from, as it read them, open or not: what
/// names what runs once they are not open.
#[derive(Clone, Default)]
pub struct Documents(Arc<Vec<Part>>);

impl std::fmt::Debug for Documents {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Documents").field(&self.0.len()).finish()
    }
}

impl From<Vec<Part>> for Documents {
    fn from(parts: Vec<Part>) -> Self {
        Self(Arc::new(parts))
    }
}

impl Documents {
    /// The name and the contents of the document numbered `document`, named
    /// as its tab would be.
    pub(in crate::studio) fn find(&self, document: u128) -> Option<(&str, &Authoring)> {
        let mut parts = self.0.iter();
        let part = parts.find(|part| part.authoring.id().number() == document)?;
        let name = part.name.as_str();
        // One that was not open is told by its path in the project.
        let stem = part.key.is_none().then(|| Path::new(name).file_stem());
        let stem = stem.flatten().and_then(std::ffi::OsStr::to_str);
        Some((stem.map_or(name, |stem| stem), &part.authoring))
    }
}

#[cfg(test)]
impl Documents {
    /// One that was not open, at `path` in the project.
    pub(in crate::studio) fn unopened(path: &str, data: &DocumentData) -> Option<Self> {
        let part = part(None, String::from(path), data).ok()?;
        Some(Self::from(vec![part]))
    }
}

/// What it made of them, and the files it read.
pub(super) struct Compiled {
    pub(super) generated: Generated,
    /// The tools of the Godot editor, when the whole project was asked for:
    /// what it has of them, or that it has none.
    pub(super) tools: Option<Option<Generated>>,
    pub(super) closed: Vec<Closed>,
    /// What the files of the project say against them.
    pub(super) notes: Vec<Line>,
    /// The documents it read, to say where in them something is.
    pub(super) parts: Vec<Part>,
}

fn failed(text: String) -> Box<Finished> {
    Box::new(Finished::failed(text, None))
}

/// The engine joined with the classes the project has now. Those of the
/// documents are left out: the program that is made declares them.
fn joined(checked: &Catalog, known: Option<&Catalog>, parts: &[Part]) -> Catalog {
    let ours = |name: &str| {
        let mut classes = parts
            .iter()
            .flat_map(|part| part.authoring.symbols().registered());
        classes.any(|class| class == name)
    };
    let owners = checked.owners().iter();
    let owners = owners.filter(|owner| !ours(&owner.name)).cloned().collect();
    let domains = checked.domains().to_vec();
    let kept = Catalog::new(checked.engine(), owners, domains);
    let checked = match kept {
        Some(kept) => kept,
        None => checked.clone(),
    };
    match known {
        Some(known) => checked.joined(known),
        None => checked,
    }
}

pub(super) fn part(
    key: Option<u64>,
    name: String,
    data: &DocumentData,
) -> Result<Part, Box<Finished>> {
    match Authoring::restore(data) {
        Ok(authoring) => Ok(Part {
            key,
            name,
            authoring,
        }),
        Err(error) => {
            let mut text = [&name, ": ", error.message()].concat();
            if let Some(about) = data.about(error) {
                text.extend([" (", &about, ")"]);
            }
            Err(failed(text))
        }
    }
}

/// A line for each reason, in the order found: each leads to its own node.
/// What the compiler accepts and the author should look at, as a line.
pub(super) fn warned(warning: &Warning) -> Line {
    let mut text = [warning.id, ": ", warning.message].concat();
    if let Some(note) = &warning.note {
        text.extend([" · ", note]);
    }
    Line {
        level: Level::Warning,
        text,
        target: target_of(&warning.origin),
    }
}

fn refused(parts: &[Part], refusals: &Refusals) -> Box<Finished> {
    let lines = refusals.all().iter().map(|refusal| {
        let mut text = refusal.to_string();
        let places = refusal.origin.iter().chain(&refusal.others);
        text.extend(places.map(|origin| place(parts, origin)));
        let mut target = refusal.origin.as_ref().and_then(target_of);
        if let Reason::BeatContent { beat, .. } = refusal.reason {
            target = target.map(|held| held.at_beat(beat));
        }
        if let Reason::Animation { part, .. } = refusal.reason {
            target = target.map(|held| held.at_part(part));
            let origin = refusal.origin.as_ref();
            if let Some(name) = origin.and_then(|origin| machine_part_named(parts, origin, part)) {
                text.extend([" · ", &name]);
            }
        }
        if let Reason::StateContent { state, .. } = refusal.reason {
            target = target.map(|held| held.at_state(state));
        }
        if let Some(Origin::Declaration { document, symbol }) = refusal.origin {
            let same = |part: &&Part| part.authoring.id().number() == document;
            let symbols = parts.iter().find(same).map(|part| part.authoring.symbols());
            let named = symbols.and_then(|held| about(held, symbol, &refusal.reason));
            if let Some(named) = named {
                text.extend([" · ", &named.name]);
                if let Some(field) = &named.lacking {
                    text.extend([" · ", field]);
                }
            }
        }
        Line {
            level: Level::Error,
            text,
            target,
        }
    });
    let warnings = refusals.warnings().iter().map(|warning| {
        let mut line = warned(warning);
        line.text.push_str(&place(parts, &warning.origin));
        line
    });
    Box::new(Finished {
        refused: true,
        lines: lines.chain(warnings).collect(),
        ..Finished::default()
    })
}

impl Asked {
    /// Where the open documents are.
    pub(super) fn paths(&self) -> Vec<PathBuf> {
        let paths = self.open.iter().filter_map(|open| open.path.clone());
        paths.collect()
    }

    /// Whether the project is made of other documents than these.
    pub(super) fn is_elsewhere(&self, cancel: &AtomicBool) -> Result<bool, String> {
        match &self.folder {
            Some(folder) if !self.whole => Ok(!folder.files(cancel)?.is_empty()),
            _ => Ok(false),
        }
    }

    /// `store` made to build with the engine of `native` and, when the library
    /// is for the project, with its handwritten modules.
    pub(super) fn home(&self, store: Store, native: &Native, elsewhere: bool) -> Store {
        let store = store.with_engine(native.engine.clone());
        match &self.folder {
            Some(folder) if !elsewhere => store.with_project(folder.path()),
            _ => store,
        }
    }

    /// Takes out of the project what an earlier build listed for the translation table it
    /// wrote, and says that the table, if still there, is not read.
    pub(super) fn retire_table(&self, done: &mut Finished) {
        let Some(folder) = self.folder.as_ref().filter(|_| !done.elsewhere) else {
            return;
        };
        let text = match builder::retire_dialogue_lines(folder.path()) {
            Ok(false) => return,
            Ok(true) => [
                builder::DIALOGUE_LINES,
                " is no longer read: translations go in a data table of the structure Translation, with a text field Key and one for each language (es, fr, ...).",
            ]
            .concat(),
            Err(error) => [
                "The old translations are still listed in the project settings: ",
                &error.to_string(),
            ]
            .concat(),
        };
        done.lines.push(Line {
            level: Level::Warning,
            text,
            target: None,
        });
    }

    /// Whether it was asked from a document of tools.
    pub(super) fn is_tool(&self) -> bool {
        let root = self.open.iter().find(|open| open.key == self.root);
        root.is_some_and(|open| open.data.symbols.settings.tool)
    }

    /// The classes a native build of the project is held to, with the
    /// manifests of its extensions checked against what the engine reports,
    /// which loads them. Nothing for a build of anything else.
    fn checked(
        &self,
        native: Option<&Native>,
        cancel: &AtomicBool,
    ) -> Result<Option<Catalog>, Box<Finished>> {
        let folder = self.folder.as_ref().filter(|_| self.whole);
        let Some((native, folder)) = native.zip(folder) else {
            return Ok(None);
        };
        let project = (folder.path(), &[][..]);
        builder::checked_classes(&native.root, Some(&native.engine), project, cancel)
            .map_err(|error| failed(error.to_string()))
    }

    pub(super) fn compiled(
        &self,
        (engine, native): (Option<&Catalog>, Option<&Native>),
        cancel: &AtomicBool,
    ) -> Result<Compiled, Box<Finished>> {
        let checked = self.checked(native, cancel)?;
        let mut parts = Vec::new();
        for open in &self.open {
            parts.push(part(Some(open.key), open.name.clone(), &open.data)?);
        }
        let mut closed = Vec::new();
        if let Some(folder) = self.folder.as_ref().filter(|_| self.whole) {
            for (held, data) in folder.closed(&self.paths(), cancel).map_err(failed)? {
                parts.push(part(None, folder.shown(&held.path), &data)?);
                closed.push(held);
            }
        }
        let told = refreshed(&mut parts);
        let input = if self.whole {
            Input::project(parts.iter().map(|part| &part.authoring))
        } else {
            let root = parts.iter().find(|part| part.key == Some(self.root));
            let root = root.ok_or_else(|| failed(String::from("The document is not open")))?;
            let find = |id: DocumentId| {
                let found = parts.iter().find(|part| part.authoring.id() == id);
                found.map(|part| &part.authoring)
            };
            Input::capture(&root.authoring, find)
        };
        let tools = self.whole.then(|| {
            let documents = parts.iter().map(|part| &part.authoring);
            Input::tools(documents).transpose()
        });
        let admitted = input.and_then(|input| Ok((input, tools.transpose()?)));
        let held = self.reference.as_ref();
        let known = held.map(Shared::catalog).or(engine);
        let joined = checked.map(|checked| joined(&checked, known, &parts));
        let reference = joined.as_ref().or(known);
        // What was just checked is exact, and holds the classes of extensions.
        let exact = held.and_then(|held| {
            let catalog = held.exact()?;
            Some(match &joined {
                Some(joined) => (joined, true),
                None => (catalog, held.holds_classes()),
            })
        });
        let made = |input: Input<'_>| {
            let input = match exact {
                Some((catalog, extensions)) => input.agreeing(catalog, extensions)?,
                None => input,
            };
            compile(&input.against(reference))
        };
        let generated = admitted.and_then(|(input, tools)| {
            let generated = made(input)?;
            let tools = tools.map(|held| held.map(made).transpose());
            Ok((generated, tools.transpose()?))
        });
        match generated {
            Ok((generated, tools)) => {
                let documents = parts.iter().map(|part| &part.authoring);
                let folder = self.folder.as_ref().filter(|_| self.whole);
                let mut notes =
                    folder.map_or_else(Vec::new, |folder| notes(folder, documents, cancel));
                notes.extend(told);
                Ok(Compiled {
                    generated,
                    tools,
                    closed,
                    notes,
                    parts,
                })
            }
            Err(refusals) => {
                let mut refused = refused(&parts, &refusals);
                refused.lines.extend(told);
                refused.closed = closed;
                Err(refused)
            }
        }
    }
}
