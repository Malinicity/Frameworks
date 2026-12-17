//! Moving between graphs: the trail of graphs that were left, and the search
//! over every graph of every open document.

use super::{DockTab, GraphTab, Message, Studio};
use crate::graph::CameraAction;
use iced::Task;
use iced::widget::operation;
use visual::graph::{Graph, NodeId, Revision};

pub(super) const QUERY_ID: &str = "frameworks-graph-search";
/// Entries kept on the trail, and results kept of one search.
const TRAIL: usize = 128;
const HITS: usize = 500;

#[derive(Clone, Debug)]
pub enum Nav {
    Back,
    Forward,
    FindAll,
    Query(String),
    Reveal(usize),
}

/// What a menu entry or a shortcut asks for.
#[derive(Clone, Copy, Debug)]
pub enum Go {
    Back,
    Forward,
    FindAll,
}

#[derive(Debug)]
struct Visit {
    tab: GraphTab,
    selection: Vec<NodeId>,
}

#[derive(Debug, Default)]
pub(super) struct Travel {
    back: Vec<Visit>,
    ahead: Vec<Visit>,
    query: String,
    hits: Vec<Hit>,
}

impl From<Go> for Nav {
    fn from(go: Go) -> Self {
        match go {
            Go::Back => Self::Back,
            Go::Forward => Self::Forward,
            Go::FindAll => Self::FindAll,
        }
    }
}

impl Travel {
    #[cfg(test)]
    pub fn clear(&mut self) {
        self.back.clear();
        self.ahead.clear();
    }
}

#[derive(Debug)]
pub(super) struct Hit {
    pub tab: GraphTab,
    pub node: Option<NodeId>,
    revision: Revision,
    pub label: String,
}

fn mentions(text: &str, lowered: &str) -> bool {
    text.to_lowercase().contains(lowered)
}

fn matching(graph: &Graph, lowered: &str) -> impl Iterator<Item = (Option<NodeId>, String)> {
    let nodes = graph.nodes().filter_map(move |node| {
        let title = node.title();
        if mentions(title, lowered) || mentions(node.kind().category(), lowered) {
            return Some((Some(node.id()), String::from(title)));
        }
        let mut pins = node.inputs().iter().chain(node.outputs());
        let pin = pins.find(|spec| mentions(spec.label(), lowered))?;
        Some((Some(node.id()), [title, " · ", pin.label()].concat()))
    });
    let frames = graph
        .frames()
        .filter(move |frame| mentions(frame.title(), lowered));
    nodes.chain(frames.map(|frame| (None, [frame.title(), " · comment"].concat())))
}

impl Studio {
    /// Note the graph in front before another one takes its place.
    pub(super) fn leave(&mut self, towards: GraphTab) {
        if towards == self.workspace.active {
            return;
        }
        if self.travel.back.len() == TRAIL {
            self.travel.back.remove(0);
        }
        self.travel.ahead.clear();
        let visit = self.visit();
        self.travel.back.push(visit);
    }

    fn visit(&self) -> Visit {
        Visit {
            tab: self.workspace.active,
            selection: self.selection.clone(),
        }
    }

    fn exists(&self, tab: GraphTab) -> bool {
        let document = self.workspace.get(tab.document());
        document.is_some_and(|document| document.authoring().session(tab.graph()).is_some())
    }

    pub(super) fn navigate(&mut self, nav: Nav) -> Task<Message> {
        match nav {
            Nav::Back => self.travel_to(true),
            Nav::Forward => self.travel_to(false),
            Nav::Query(query) => {
                self.travel.query = query;
                self.search();
                Task::none()
            }
            Nav::FindAll => {
                self.dock = DockTab::Search;
                self.diagnostics = true;
                self.search();
                operation::focus(QUERY_ID).chain(operation::select_all(QUERY_ID))
            }
            Nav::Reveal(index) => self.reveal(index),
        }
    }

    fn travel_to(&mut self, back: bool) -> Task<Message> {
        loop {
            let trail = if back {
                &mut self.travel.back
            } else {
                &mut self.travel.ahead
            };
            let Some(visit) = trail.pop() else {
                self.status = "There is nowhere further to go";
                return Task::none();
            };
            if !self.exists(visit.tab) || visit.tab == self.workspace.active {
                continue;
            }
            let left = self.visit();
            if back {
                self.travel.ahead.push(left);
            } else {
                self.travel.back.push(left);
            }
            self.workspace.open(visit.tab);
            // No camera request: the canvas puts back the view it had there.
            self.declarations.select(None);
            self.add_position = None;
            self.select(None);
            self.select_nodes(&visit.selection, super::Combine::Replace);
            self.status = "Graph opened";
            return self.reset_dock_scroll();
        }
    }

    fn search(&mut self) {
        let lowered = self.travel.query.trim().to_lowercase();
        self.travel.hits.clear();
        if lowered.is_empty() {
            return;
        }
        let mut hits = Vec::new();
        for document in self.workspace.documents() {
            let authoring = document.authoring();
            for (id, name) in authoring.graphs() {
                let Some(session) = authoring.session(id) else {
                    continue;
                };
                let tab = self.workspace.tab(document.key(), id.number());
                let room = HITS.saturating_sub(hits.len());
                let found = matching(session.graph(), &lowered).take(room);
                hits.extend(found.map(|(node, label)| Hit {
                    tab,
                    node,
                    revision: session.revision(),
                    label: [name, "  ›  ", label.as_str()].concat(),
                }));
            }
        }
        self.travel.hits = hits;
    }

    pub(super) fn search_query(&self) -> &str {
        &self.travel.query
    }

    pub(super) fn search_hits(&self) -> &[Hit] {
        &self.travel.hits
    }

    fn reveal(&mut self, index: usize) -> Task<Message> {
        let Some(hit) = self.travel.hits.get(index) else {
            return Task::none();
        };
        let (tab, node, revision) = (hit.tab, hit.node, hit.revision);
        if !self.exists(tab) {
            self.search();
            self.status = "That graph is no longer open";
            return Task::none();
        }
        let opened = self.update(Message::OpenGraph(tab));
        if self.session().revision() != revision {
            self.search();
            self.status = "The graph changed. The results have been refreshed";
            return opened;
        }
        let Some(node) = node else {
            return opened;
        };
        self.select(Some(node));
        let framed = self.update(Message::Camera(CameraAction::FrameSelection));
        Task::batch([opened, framed])
    }
}

#[cfg(test)]
mod tests;
