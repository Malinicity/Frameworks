//! From the documents of a request to the program they make.

use super::Line;
use super::notes::notes;
use super::project::{Closed, Folder};
use super::script_sources::Sources;
use super::target::target_of;
use super::worker::{Finished, Native};
use crate::storage;
use crate::studio::declare::full_name;
use crate::studio::reference::{self, Shared};
use compiler::{Generated, Input, Origin, Refusal, compile};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};
use visual::authoring::Authoring;
use visual::catalog::Catalog;
use visual::document::{DocumentData, DocumentId};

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
    /// The engine, whose class names are taken.
    pub(super) reference: Option<Shared>,
    /// Whether the project may be run to ask what its scripts declare: its
    /// author asked for a build of it.
    pub(super) inspect_project: bool,
}

const NO_PROJECT: &str = "These documents use scripts of a project. Choose its folder in File > Preferences to build them.";

/// What the project said of its scripts when it was asked, and from what.
struct Inspected {
    catalog: Catalog,
    sources: Arc<Sources>,
    took: Duration,
}

/// One document that takes part, and what to call it.
struct Part {
    key: Option<u64>,
    name: String,
    authoring: Authoring,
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
    /// The scripts the classes were read from, when the project was asked.
    pub(super) scripts: Option<Arc<Sources>>,
    /// How long asking took.
    pub(super) inspected: Option<Duration>,
}

fn failed(text: String) -> Box<Finished> {
    Box::new(Finished::failed(text, None))
}

fn part(key: Option<u64>, name: String, data: &DocumentData) -> Result<Part, Box<Finished>> {
    match Authoring::restore(data) {
        Ok(authoring) => Ok(Part {
            key,
            name,
            authoring,
        }),
        Err(error) => Err(failed([&name, ": ", error.message()].concat())),
    }
}

/// Where `origin` is, in the author's words.
fn place(parts: &[Part], origin: &Origin) -> String {
    let same = |part: &&Part| part.authoring.id().number() == origin.document();
    let mut held = parts.iter().filter(same);
    let Some(part) = held.next() else {
        return String::new();
    };
    let mut text = [" · ", &part.name].concat();
    for other in held {
        text.extend([" and ", &other.name]);
    }
    // The bodies it was used through come first, as the author reads them.
    if let Origin::Node { graph, through, .. } = origin {
        let graphs = through.iter().map(|used| used.graph).chain([*graph]);
        let names = graphs.filter_map(|graph| part.authoring.name(graph));
        text.extend(names.flat_map(|name| [" · ", name]));
    }
    if let Origin::Declaration { symbol, .. } = origin
        && let Some(name) = full_name(&part.authoring, *symbol)
    {
        text.extend([" · ", &name]);
    }
    text
}

fn refused(parts: &[Part], refusal: &Refusal) -> Box<Finished> {
    let mut text = refusal.to_string();
    let places = refusal.origin.iter().chain(&refusal.others);
    text.extend(places.map(|origin| place(parts, origin)));
    let target = refusal.origin.as_ref().and_then(target_of);
    Box::new(Finished {
        refused: true,
        ..Finished::failed(text, target)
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

    /// Whether it was asked from a document of tools.
    pub(super) fn is_tool(&self) -> bool {
        let root = self.open.iter().find(|open| open.key == self.root);
        root.is_some_and(|open| open.data.symbols.settings.tool)
    }

    /// Ask the project what the scripts its `parts` use declare now.
    fn inspected(
        &self,
        parts: &[Part],
        native: &Native,
        cancel: &AtomicBool,
    ) -> Result<Inspected, String> {
        let folder = self.folder.as_ref().ok_or(NO_PROJECT)?;
        let classes = parts
            .iter()
            .flat_map(|part| &part.authoring.symbols().classes);
        let ours: Vec<_> = classes.map(|held| String::from(&*held.name)).collect();
        let started = Instant::now();
        let sources = Sources::capture(folder.path(), cancel)?;
        let place = (folder, &*ours);
        let catalog = reference::exact_project(&native.root, &native.engine, place, cancel)?;
        sources.holds(cancel)?;
        Ok(Inspected {
            catalog,
            sources: Arc::new(sources),
            took: started.elapsed(),
        })
    }

    pub(super) fn compiled(
        &self,
        cancel: &AtomicBool,
        native: Option<&Native>,
    ) -> Result<Compiled, Box<Finished>> {
        let mut parts = Vec::new();
        for open in &self.open {
            parts.push(part(Some(open.key), open.name.clone(), &open.data)?);
        }
        let mut closed = Vec::new();
        if let Some(folder) = self.folder.as_ref().filter(|_| self.whole) {
            for (held, data) in folder.closed(&self.paths(), cancel).map_err(failed)? {
                parts.push(part(None, storage::display(&held.path), &data)?);
                closed.push(held);
            }
        }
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
        let mut project = None;
        if let (Ok((input, tools)), Some(native)) = (&admitted, native)
            && self.inspect_project
        {
            let tools = tools.iter().flatten();
            if { tools.chain([input]) }.any(Input::needs_project_catalog) {
                let inspected = self.inspected(&parts, native, cancel);
                project = Some(inspected.map_err(failed)?);
            }
        }
        let reference = self.reference.as_ref().map(Shared::catalog);
        let exact = self.reference.as_ref().and_then(Shared::exact);
        let made = |input: Input<'_>| {
            let input = match (&project, exact) {
                (Some(project), _) => input.agreeing_project(&project.catalog)?,
                (None, Some(catalog)) => input.agreeing(catalog)?,
                (None, None) => input,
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
                let notes = folder.map_or_else(Vec::new, |folder| notes(folder, documents, cancel));
                Ok(Compiled {
                    generated,
                    tools,
                    closed,
                    notes,
                    inspected: project.as_ref().map(|held| held.took),
                    scripts: project.map(|held| held.sources),
                })
            }
            Err(refusal) => {
                let mut refused = refused(&parts, &refusal);
                refused.closed = closed;
                Err(refused)
            }
        }
    }
}
