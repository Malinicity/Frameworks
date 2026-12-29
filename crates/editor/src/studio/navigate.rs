//! Moving between graphs: the trail of graphs that were left, and what is
//! looked for in the documents of the project.

mod left;
mod marks;
mod search;
mod shelf;
mod spread;

use super::build::Target;
use super::{DockTab, GraphTab, Message, Studio};
use crate::graph::CameraAction;
use iced::Task;
use iced::widget::operation;
pub use marks::{Marking, Which};
pub use search::Hit;
use search::Subject;
pub(crate) use search::{matching, named};
use shelf::Shelf;
pub use spread::Spread;
use visual::graph::{NodeId, Position, Revision, SymbolId};

pub(super) const QUERY_ID: &str = "frameworks-graph-search";
/// Entries kept on the trail.
const TRAIL: usize = 128;

#[derive(Clone, Debug)]
pub enum Nav {
    Back,
    Forward,
    FindAll,
    Query(String),
    Reveal(usize),
    /// Where the project uses a declaration of the document in front.
    Uses(SymbolId),
    /// What the project depends on, with the uses of each.
    Depends,
    /// What the project declares for the game rules: attributes, tags, effects.
    Rules,
    /// Give what is inspected the name that was typed, in the whole project.
    Rename,
    Marks,
    Mark(Marking),
    Isolate,
    /// Go to the next result, or to the one before.
    Step(bool),
    /// Show the result the keyboard is on.
    Enter,
    /// What was read of the project for a request, and what it was for.
    Read(u64, Shelf, Wish),
}

/// What the documents of the project are read for.
#[derive(Clone, Debug, Default)]
pub enum Wish {
    #[default]
    Text,
    Uses(Subject, String),
    Depends,
    Marks,
    /// Rows that something else worked out.
    Rows(String),
    Rename(SymbolId, String),
}

/// Where a result leads.
#[derive(Clone, Copy, Debug)]
pub enum Place {
    Open {
        tab: GraphTab,
        node: Option<NodeId>,
        revision: Revision,
    },
    Far(Target),
}

/// What a menu entry or a shortcut asks for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Go {
    Back,
    Forward,
    FindAll,
    Depends,
    Rules,
    Marks,
    /// Put a bookmark on the selected node, or at a place.
    Mark(Option<Position>),
    /// Show in full only what is related to the selection, or everything.
    Isolate,
}

#[derive(Debug)]
pub(super) struct Visit {
    tab: GraphTab,
    selection: Vec<NodeId>,
}

#[derive(Debug, Default)]
pub(super) struct Travel {
    /// Whether only what is related to the selection is shown in full.
    pub(super) isolated: bool,
    back: Vec<Visit>,
    ahead: Vec<Visit>,
    query: String,
    hits: Vec<Hit>,
    /// The bookmark each result is of, when they are bookmarks.
    marks: Vec<Which>,
    /// What the results are of.
    shown: Wish,
    /// The result the keyboard is on.
    chosen: usize,
    shelf: Shelf,
    /// The newest reading of the project, and whether it goes on.
    token: u64,
    reading: bool,
}

impl From<Go> for Nav {
    fn from(go: Go) -> Self {
        match go {
            Go::Back => Self::Back,
            Go::Forward => Self::Forward,
            Go::FindAll => Self::FindAll,
            Go::Depends => Self::Depends,
            Go::Rules => Self::Rules,
            Go::Marks => Self::Marks,
            Go::Mark(at) => Self::Mark(Marking::Add(at)),
            Go::Isolate => Self::Isolate,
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

impl Studio {
    /// Note the graph in front before another one takes its place.
    pub(super) fn leave(&mut self, towards: GraphTab) {
        if towards != self.workspace.active {
            let visit = self.visit();
            self.push_back(visit);
        }
    }

    /// Put on the trail a graph that was noted before another took its place.
    pub(super) fn remember(&mut self, visit: Visit) {
        if visit.tab != self.workspace.active {
            self.push_back(visit);
        }
    }

    fn push_back(&mut self, visit: Visit) {
        if self.travel.back.len() == TRAIL {
            self.travel.back.remove(0);
        }
        self.travel.ahead.clear();
        self.travel.back.push(visit);
    }

    pub(super) fn visit(&self) -> Visit {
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
                self.travel.shown = Wish::Text;
                self.look();
                Task::none()
            }
            Nav::FindAll => {
                let focus = self.show_search();
                Task::batch([self.consult(Wish::Text), focus])
            }
            Nav::Reveal(index) => self.reveal(index),
            Nav::Uses(id) => {
                let Some(document) = self.workspace.document() else {
                    return Task::none();
                };
                let authoring = document.authoring();
                let subject = Subject::of(authoring, id);
                let name = Subject::name(authoring, id);
                let focus = self.show_search();
                Task::batch([self.consult(Wish::Uses(subject, name)), focus])
            }
            Nav::Depends => {
                let focus = self.show_search();
                Task::batch([self.consult(Wish::Depends), focus])
            }
            Nav::Rules => {
                let hits = self
                    .sources()
                    .flat_map(|(_, _, authoring)| compiler::browse(authoring.symbols()))
                    .map(|label| Hit { label, place: None })
                    .collect();
                self.show_rows(String::from("What the game rules declare"), hits)
            }
            Nav::Marks => {
                let focus = self.show_search();
                Task::batch([self.consult(Wish::Marks), focus])
            }
            Nav::Isolate => {
                self.travel.isolated = !self.travel.isolated;
                Task::none()
            }
            Nav::Mark(act) => self.marking(act),
            Nav::Step(back) => self.step_hit(back),
            Nav::Enter => self.reveal(self.travel.chosen),
            Nav::Rename => match self.declarations.selected() {
                Some(id) => {
                    let name = self.declarations.name.trim().to_owned();
                    self.consult(Wish::Rename(id, name))
                }
                None => Task::none(),
            },
            Nav::Read(token, shelf, wish) if token == self.travel.token => {
                self.travel.reading = false;
                self.travel.shelf = shelf;
                // A rename asks a decision, which cannot take the place of another.
                if self.files.dialog.is_some() && matches!(wish, Wish::Rename(..)) {
                    self.status = "It was not renamed · ask again";
                    return Task::none();
                }
                self.consulted(wish)
            }
            Nav::Read(..) => Task::none(),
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

    /// Show the page with the keyboard in it: arrows go through the results
    /// and Enter shows one.
    fn show_search(&mut self) -> Task<Message> {
        self.dock = DockTab::Search;
        self.diagnostics = true;
        self.travel.chosen = 0;
        operation::focus(QUERY_ID).chain(operation::select_all(QUERY_ID))
    }

    fn step_hit(&mut self, back: bool) -> Task<Message> {
        let places = self.travel.hits.iter().enumerate();
        let mut places = places.filter(|(_, hit)| hit.place.is_some());
        let from = self.travel.chosen;
        let next = if back {
            places.rev().find(|(index, _)| *index < from)
        } else {
            places.find(|(index, _)| *index > from)
        };
        let Some((index, _)) = next else {
            return Task::none();
        };
        self.travel.chosen = index;
        let above = (index as u32 * super::SEARCH_ROW).saturating_sub(super::SEARCH_ROW * 2);
        self.dock_scroll = above;
        operation::scroll_to(
            super::DOCK_SCROLL_ID,
            iced::widget::scrollable::AbsoluteOffset {
                x: 0.0,
                y: above as f32,
            },
        )
    }

    pub(super) fn is_chosen(&self, index: usize) -> bool {
        self.travel.chosen == index
    }

    /// Do what the project was read for.
    fn consulted(&mut self, wish: Wish) -> Task<Message> {
        if let Wish::Rename(id, name) = &wish {
            return self.ask_spread(*id, name);
        }
        self.travel.shown = wish;
        self.look();
        self.reset_dock_scroll()
    }

    /// Show `hits`, which stay as they are until something else is asked.
    pub(super) fn show_rows(&mut self, title: String, hits: Vec<Hit>) -> Task<Message> {
        self.travel.shown = Wish::Rows(title);
        self.travel.hits = hits;
        self.show_search()
    }

    /// Look again for what is shown, in the documents as they are now.
    fn look(&mut self) {
        self.travel.chosen = 0;
        self.travel.hits = match &self.travel.shown {
            Wish::Uses(subject, _) => self.uses(subject),
            Wish::Depends => self.dependencies(),
            Wish::Rows(_) => return,
            Wish::Marks => {
                let (hits, marks) = self.marks().into_iter().unzip();
                self.travel.marks = marks;
                hits
            }
            Wish::Text | Wish::Rename(..) => {
                let lowered = self.travel.query.trim().to_lowercase();
                if lowered.is_empty() {
                    Vec::new()
                } else {
                    self.matches(&lowered)
                }
            }
        };
    }

    /// What the results are of, when it is not what was typed.
    pub(super) fn search_title(&self) -> Option<String> {
        match &self.travel.shown {
            Wish::Uses(_, name) => Some(["Uses of ", name, " in the project"].concat()),
            Wish::Depends => Some(String::from("What the project depends on")),
            Wish::Marks => Some(String::from("Bookmarks")),
            Wish::Rows(title) => Some(title.clone()),
            Wish::Text | Wish::Rename(..) => None,
        }
    }

    pub(super) const fn is_reading(&self) -> bool {
        self.travel.reading
    }

    /// The documents of the project that could not be read, and why.
    pub(super) fn unread(&self) -> &[String] {
        &self.travel.shelf.unread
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
        let (tab, node, revision) = match hit.place {
            Some(Place::Open {
                tab,
                node,
                revision,
            }) => (tab, node, revision),
            Some(Place::Far(target)) => return self.goto(target),
            None => return Task::none(),
        };
        if !self.exists(tab) {
            self.look();
            self.status = "That graph is no longer open";
            return Task::none();
        }
        let opened = self.update(Message::OpenGraph(tab));
        if self.session().revision() != revision {
            self.look();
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
