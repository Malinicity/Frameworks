mod view;

use crate::theme;
use iced::Element;
use iced::widget::{container, text};
use visual::graph::{Edit, Endpoint, GraphError, Kind, NodeId, Pin, Position, Revision, Session};

const NODE_RESERVE: usize = 16_384;
const HISTORY_RESERVE: usize = 4_096;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Menu {
    File,
    Edit,
    Graph,
    Refactor,
    Build,
    Debug,
    View,
    Tools,
    Help,
}

impl Menu {
    const ALL: [Self; 9] = [
        Self::File,
        Self::Edit,
        Self::Graph,
        Self::Refactor,
        Self::Build,
        Self::Debug,
        Self::View,
        Self::Tools,
        Self::Help,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::File => "File",
            Self::Edit => "Edit",
            Self::Graph => "Graph",
            Self::Refactor => "Refactor",
            Self::Build => "Build",
            Self::Debug => "Debug",
            Self::View => "View",
            Self::Tools => "Tools",
            Self::Help => "Help",
        }
    }
}

#[derive(Clone, Debug)]
pub enum Message {
    Menu(Menu),
    Select(Option<NodeId>),
    Commit(Revision, Edit),
    Add(Kind),
    Delete,
    Duplicate,
    Undo,
    Redo,
    Search(String),
    Name(String),
    Rename,
    Inspector,
    Explorer,
    Diagnostics,
    Validate,
    About,
}

pub enum App {
    Ready(Box<Studio>),
    Failed(GraphError),
}

impl App {
    pub fn new() -> Self {
        match Studio::new() {
            Ok(studio) => Self::Ready(Box::new(studio)),
            Err(error) => Self::Failed(error),
        }
    }

    pub fn update(&mut self, message: Message) {
        if let Self::Ready(studio) = self {
            studio.update(message);
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        match self {
            Self::Ready(studio) => studio.view(),
            Self::Failed(error) => container(text(error.message()).color(theme::RED))
                .padding(24)
                .into(),
        }
    }
}

pub struct Studio {
    session: Session,
    selected: Option<NodeId>,
    menu: Option<Menu>,
    search: String,
    name: String,
    status: &'static str,
    explorer: bool,
    inspector: bool,
    diagnostics: bool,
}

fn sample(session: &mut Session) -> Result<(), GraphError> {
    let mut add = |kind, x, y| {
        session
            .apply(session.revision(), Edit::Add(kind, Position::new(x, y)))?
            .ok_or(GraphError::MissingNode)
    };
    let event = add(Kind::Damage, 20, 100)?;
    let health = add(Kind::Health, 20, 260)?;
    let subtract = add(Kind::Subtract, 245, 220)?;
    let setter = add(Kind::SetHealth, 480, 100)?;
    let compare = add(Kind::Compare, 480, 260)?;
    let branch = add(Kind::Branch, 710, 100)?;
    for (a, ap, b, bp) in [
        (event, Pin::Next, setter, Pin::Enter),
        (setter, Pin::Next, branch, Pin::Enter),
        (health, Pin::Value, subtract, Pin::Left),
        (event, Pin::Amount, subtract, Pin::Right),
        (subtract, Pin::Result, setter, Pin::Value),
        (subtract, Pin::Result, compare, Pin::Left),
        (compare, Pin::Result, branch, Pin::Condition),
    ] {
        session.apply(
            session.revision(),
            Edit::Connect(Endpoint { node: a, pin: ap }, Endpoint { node: b, pin: bp }),
        )?;
    }
    session.clear_history();
    Ok(())
}

impl Studio {
    fn new() -> Result<Self, GraphError> {
        let mut session = Session::new(NODE_RESERVE, HISTORY_RESERVE)?;
        sample(&mut session)?;
        Ok(Self {
            session,
            selected: None,
            menu: None,
            search: String::new(),
            name: String::new(),
            status: "Sample document · Godot disconnected",
            explorer: true,
            inspector: true,
            diagnostics: true,
        })
    }

    fn select(&mut self, id: Option<NodeId>) {
        let id = id.filter(|id| self.session.graph().node(*id).is_some());
        self.selected = id;
        self.name.clear();
        if let Some(node) = id.and_then(|id| self.session.graph().node(id)) {
            self.name.push_str(node.title());
        }
    }

    fn commit(&mut self, revision: Revision, edit: Edit) {
        match self.session.apply(revision, edit) {
            Ok(id) => {
                self.select(id);
                self.status = "Edit accepted · document modified";
            }
            Err(error) => self.status = error.message(),
        }
    }

    fn update(&mut self, message: Message) {
        if !matches!(
            &message,
            Message::Menu(_) | Message::Search(_) | Message::Name(_)
        ) {
            self.menu = None;
        }
        let revision = self.session.revision();
        match message {
            Message::Menu(menu) => self.menu = (self.menu != Some(menu)).then_some(menu),
            Message::Select(id) => self.select(id),
            Message::Commit(revision, edit) => self.commit(revision, edit),
            Message::Add(kind) => {
                let offset = i32::try_from(self.session.graph().nodes().count())
                    .map_or(0, |count| count.saturating_mul(12));
                self.commit(revision, Edit::Add(kind, Position::new(100, 50 + offset)));
            }
            Message::Delete => {
                if let Some(id) = self.selected {
                    self.commit(revision, Edit::Delete(id));
                }
            }
            Message::Duplicate => {
                if let Some(id) = self.selected {
                    self.commit(revision, Edit::Duplicate(id));
                }
            }
            Message::Undo | Message::Redo => {
                let result = if matches!(message, Message::Undo) {
                    self.session.undo(revision)
                } else {
                    self.session.redo(revision)
                };
                self.select(self.selected);
                self.status = match result {
                    Ok(()) => "History updated · new revision",
                    Err(error) => error.message(),
                };
            }
            Message::Search(value) => self.search = value,
            Message::Name(value) => self.name = value,
            Message::Rename => {
                if let Some(id) = self.selected {
                    self.commit(revision, Edit::Rename(id, self.name.clone()));
                }
            }
            Message::Inspector => self.inspector = !self.inspector,
            Message::Explorer => self.explorer = !self.explorer,
            Message::Diagnostics => self.diagnostics = !self.diagnostics,
            Message::Validate => {
                self.status =
                    "Structural links valid by admission · language compilation unavailable";
            }
            Message::About => {
                self.status = "Frameworks · Rust / Iced 0.14.0 · Godot 4.8 target";
            }
        }
    }
}
