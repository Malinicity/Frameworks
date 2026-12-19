//! Bookmarks: named places to go back to. Those of a person stay with their
//! preferences; those everyone shares are part of the document.

use super::search::Hit;
use super::{Place, Wish};
use crate::studio::build::Target;
use crate::studio::files::NameTarget;
use crate::studio::{GraphTab, Message, Studio};
use iced::Task;
use visual::authoring::{Authoring, Refactor, StructureError};
use visual::document::valid_graph_name;
use visual::graph::{GraphError, NodeId, Position};
use visual::semantic::{MAX_MARKS, Mark, SymbolError};

/// One bookmark of those that are listed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Which {
    document: u128,
    index: usize,
    pub shared: bool,
    /// Whether its document is open. What it shares is changed only then.
    open: bool,
}

impl Which {
    pub const fn can_change(self) -> bool {
        self.open || !self.shared
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Marking {
    /// On the selected node, or at this place of the graph in front.
    Add(Option<Position>),
    Rename(Which),
    Remove(Which),
    /// Between everyone's and only this person's.
    Share(Which),
}

/// Where `mark` leads in `authoring`, while its graph is there.
fn leads(authoring: &Authoring, mark: &Mark) -> Option<Place> {
    let graph = authoring.session(mark.graph)?.graph();
    let mut nodes = graph.nodes().map(|node| node.id());
    let node: Option<NodeId> = nodes.find(|id| Some(id.number()) == mark.node);
    let document = authoring.id().number();
    Some(Place::Far(match node {
        Some(_) => Target::graph(document, mark.graph, node),
        None => Target::Graph {
            document,
            graph: mark.graph,
            at: Some(mark.at),
        },
    }))
}

impl Studio {
    /// Every bookmark of the project and of this person.
    pub(super) fn marks(&self) -> Vec<(Hit, Which)> {
        let mut all = Vec::new();
        let mut seen = Vec::new();
        for (key, name, authoring) in self.sources() {
            let document = authoring.id().number();
            seen.push(document);
            let shared = authoring.symbols().settings.marks.iter().enumerate();
            let own = self.prefs.marks.iter().enumerate();
            let own = own.filter(|(_, (held, _))| *held == document);
            let own = own.map(|(index, (_, mark))| (index, mark, false));
            for (index, mark, shared) in shared.map(|(at, mark)| (at, mark, true)).chain(own) {
                let graph = authoring.name(mark.graph);
                let graph = graph.map_or("its graph was deleted", |name| name);
                let hit = Hit {
                    label: [&mark.name, "  —  ", name, "  ›  ", graph].concat(),
                    place: leads(authoring, mark),
                };
                let which = Which {
                    document,
                    index,
                    shared,
                    open: key.is_some(),
                };
                all.push((hit, which));
            }
        }
        let lost = self.prefs.marks.iter().enumerate();
        let lost = lost.filter(|(_, (document, _))| !seen.contains(document));
        all.extend(lost.map(|(index, (document, mark))| {
            let hit = Hit {
                label: [&mark.name, "  —  its document is not in this project"].concat(),
                place: None,
            };
            let which = Which {
                document: *document,
                index,
                shared: false,
                open: false,
            };
            (hit, which)
        }));
        all
    }

    fn mark(&self, which: Which) -> Option<&Mark> {
        if !which.shared {
            return Some(&self.prefs.marks.get(which.index)?.1);
        }
        let mut open = self.workspace.documents().iter();
        let held = open.find(|held| held.id().number() == which.document)?;
        held.authoring().symbols().settings.marks.get(which.index)
    }

    /// Change the bookmarks `document` shares, as a step of its history.
    fn change_shared(
        &mut self,
        document: u128,
        change: impl FnOnce(&mut Vec<Mark>),
    ) -> Result<(), StructureError> {
        let mut open = self.workspace.documents().iter();
        let held = open.find(|held| held.id().number() == document);
        let held = held.ok_or(GraphError::StaleRevision)?;
        let mut settings = held.authoring().symbols().settings.clone();
        change(&mut settings.marks);
        let plan = held.plan(&Refactor::Configure(settings))?;
        let key = held.key();
        self.workspace.commit(key, plan).map(|_| ())
    }

    fn keep(&mut self, document: u128, mark: Mark) -> Result<(), StructureError> {
        if self.prefs.marks.len() == MAX_MARKS {
            return Err(SymbolError::TooManySymbols.into());
        }
        self.prefs.marks.push((document, mark));
        self.store_preferences();
        Ok(())
    }

    fn drop_mark(&mut self, which: Which) -> Result<(), StructureError> {
        if which.shared {
            return self.change_shared(which.document, |marks| {
                if which.index < marks.len() {
                    marks.remove(which.index);
                }
            });
        }
        if which.index < self.prefs.marks.len() {
            self.prefs.marks.remove(which.index);
            self.store_preferences();
        }
        Ok(())
    }

    pub(super) fn marking(&mut self, act: Marking) -> Task<Message> {
        let done = match act {
            Marking::Add(at) => return self.add_mark(at),
            Marking::Rename(which) => {
                let Some(name) = self.mark(which).map(|mark| mark.name.to_string()) else {
                    return Task::none();
                };
                return self.ask_name(NameTarget::Renamed(which), name);
            }
            Marking::Remove(which) => self.drop_mark(which),
            Marking::Share(which) => {
                let Some(mark) = self.mark(which).cloned() else {
                    return Task::none();
                };
                let added = if which.shared {
                    self.keep(which.document, mark)
                } else {
                    self.change_shared(which.document, |marks| marks.push(mark))
                };
                added.and_then(|()| self.drop_mark(which))
            }
        };
        if let Err(error) = done {
            self.status = error.message();
        }
        self.look();
        Task::none()
    }

    fn add_mark(&mut self, at: Option<Position>) -> Task<Message> {
        let tab = self.workspace.active;
        let node = match at {
            Some(_) => None,
            None => self.selected(),
        };
        let node = node.and_then(|id| self.session().graph().node(id));
        let chosen = node.map(|node| (node.position(), node.title().to_owned()));
        let (at, name) = match (at, chosen) {
            (None, Some((at, title))) => (at, title),
            (Some(at), _) => (at, self.workspace.label(tab).to_owned()),
            (None, None) => {
                self.status = "Select the node to put the bookmark on";
                return Task::none();
            }
        };
        let node = node.map(|node| node.id().number());
        self.ask_name(NameTarget::Mark(tab, node, at), name)
    }

    /// Put a bookmark of this person, with the name that was given.
    pub(in crate::studio) fn put_mark(
        &mut self,
        (tab, node, at): (GraphTab, Option<usize>, Position),
        name: &str,
    ) -> Result<(), StructureError> {
        if !valid_graph_name(name) {
            return Err(StructureError::InvalidName);
        }
        let document = self.workspace.get(tab.document());
        let document = document.ok_or(GraphError::StaleRevision)?.id();
        let mark = Mark {
            name: name.into(),
            graph: tab.graph(),
            node,
            at,
        };
        self.keep(document.number(), mark)?;
        self.look();
        Ok(())
    }

    pub(in crate::studio) fn rename_mark(
        &mut self,
        which: Which,
        name: &str,
    ) -> Result<(), StructureError> {
        if !valid_graph_name(name) {
            return Err(StructureError::InvalidName);
        }
        if which.shared {
            self.change_shared(which.document, |marks| {
                if let Some(mark) = marks.get_mut(which.index) {
                    mark.name = name.into();
                }
            })?;
        } else if let Some((_, mark)) = self.prefs.marks.get_mut(which.index) {
            mark.name = name.into();
            self.store_preferences();
        }
        self.look();
        Ok(())
    }

    /// The bookmark that row `index` of the list is of.
    pub(in crate::studio) fn bookmark_at(&self, index: usize) -> Option<Which> {
        match self.travel.shown {
            Wish::Marks => self.travel.marks.get(index).copied(),
            _ => None,
        }
    }
}
