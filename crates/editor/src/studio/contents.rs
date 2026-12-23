//! Editing what the document holds as data: the rows of its tables and the
//! keys of its timelines. Each change is one refactor of the whole table or
//! timeline, so each is one step of history.

mod query;
mod rows;
mod sheet;
mod strip;
mod talk;
#[cfg(test)]
mod tests;
mod tree;

pub use query::{
    Msg as QueryMsg, State as Queried, runs_as as query_runs_as, title as query_title,
};
pub use rows::{Msg as RowMsg, Part as RowPart};
pub use sheet::{Sheet, read};
pub use strip::{Bend, Move, Msg as TimeMsg, Part as TimePart, State as Strip, lane, moved};
pub use talk::{BEATS_ID, Msg as TalkMsg, State as Talk};
pub use tree::{Msg as TreeMsg, State as Tree};

use super::{DockTab, Message, Studio};
use iced::Task;
use visual::authoring::Refactor;
use visual::graph::{Float, SymbolId};
use visual::semantic::{Content, Held};

const NOT_A_NUMBER: &str = "Write a number";

#[derive(Clone, Debug)]
pub enum Msg {
    Rows(RowMsg),
    Time(TimeMsg),
    Talk(TalkMsg),
    Tree(TreeMsg),
    Query(QueryMsg),
}

#[derive(Default)]
pub struct State {
    /// The document and declaration the rest is about.
    of: Option<(u64, SymbolId)>,
    pub rows: rows::State,
    pub strip: Strip,
    pub talk: Talk,
    pub tree: Tree,
    pub query: Queried,
}

impl State {
    /// Drop what is typed and not applied.
    pub fn forget_typed(&mut self) {
        self.rows.typed = None;
        self.strip.forget_typed();
        self.talk.typed = None;
        self.tree.typed = None;
        self.query.typed = None;
    }
}

/// A finite number as it is typed.
fn number(text: &str) -> Result<Float, &'static str> {
    let held = text.trim().parse().ok().and_then(Float::new);
    held.ok_or(NOT_A_NUMBER)
}

impl Studio {
    /// The table or timeline the Inspector shows.
    pub(super) fn content(&self) -> Option<&Content> {
        let id = self.declarations.selected()?;
        let authoring = self.workspace.document()?.authoring();
        authoring.symbols().content(id)
    }

    pub(super) fn content_message(&mut self, message: Msg) -> Task<Message> {
        self.declarations.error = None;
        match message {
            Msg::Rows(RowMsg::Import) => return self.choose_sheet(),
            Msg::Rows(message) => self.row_message(message),
            Msg::Time(message) => self.time_message(message),
            Msg::Talk(message) => self.talk_message(message),
            Msg::Tree(message) => self.tree_message(message),
            Msg::Query(message) => self.query_message(message),
        }
        Task::none()
    }

    /// Change the inspected table or timeline as one step. Returns whether
    /// the document has the change.
    fn alter(
        &mut self,
        status: &'static str,
        change: impl FnOnce(&mut Held) -> Result<(), &'static str>,
    ) -> bool {
        let Some(content) = self.content() else {
            return false;
        };
        let (id, mut what) = (content.id, content.what.clone());
        if let Err(why) = change(&mut what) {
            self.refuse(why);
            return false;
        }
        let what = Box::new(what);
        let changed = self.refactor(&Refactor::SetContent { id, what }, status);
        changed.is_some()
    }

    /// Forget what was said about another table or timeline, and show the
    /// panel of the one that is chosen.
    pub(super) fn follow_contents(&mut self) {
        let key = self.workspace.active.document();
        let content = self.content();
        let of = content.map(|held| (key, held.id));
        let panel = content.map(|held| match held.what {
            Held::Table(_) => DockTab::Table,
            Held::Timeline(_) => DockTab::Timeline,
            Held::Dialogue(_) => DockTab::Dialogue,
            Held::StateTree(_) => DockTab::StateTree,
            Held::Query(_) => DockTab::Query,
        });
        if self.contents.of != of {
            self.contents = State {
                of,
                ..State::default()
            };
            if let Some(panel) = panel
                && self.dock != DockTab::References
            {
                self.dock = panel;
                self.diagnostics = true;
            }
        }
        self.follow_state();
    }

    /// A change, an undo or a redo can move the chosen state or take it away.
    fn follow_state(&mut self) {
        let chosen = self.declarations.selected();
        let document = self.workspace.document();
        let symbols = document.map(|held| held.authoring().symbols());
        let content = symbols.zip(chosen);
        let content = content.and_then(|(symbols, id)| symbols.content(id));
        if let Some(tree) = content.and_then(Content::state_tree) {
            self.contents.tree.follow(&tree.states);
        }
    }
}
