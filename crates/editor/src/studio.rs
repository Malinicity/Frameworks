mod commands;
mod menu;
mod view;
mod workspace;
mod symbols;

pub use workspace::GraphTab;
use workspace::Workspace;
use symbols::{Group, Symbol};

use crate::graph::{CameraAction, CameraRequest};
use crate::theme;
use iced::Element;
use iced::widget::{container, text};
use menu::Submenu;
use visual::graph::{Edit, GraphError, Kind, NodeId, NodeTemplate, Position, Revision, Session};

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
    Copy,
    Cut,
    Paste(Option<Position>),
    AddHere(Position),
    Reject(GraphError),
    OpenContext(crate::graph::ContextRequest),
    DismissPopup,
    OpenGraph(GraphTab),
    CloseGraph(GraphTab),
    ToggleGroup(Group),
    InspectSymbol(Symbol),
    SetTarget(visual::graph::Target),
    SetEnabled(bool),
    SetBreakpoint(bool),
    Snap,
    Submenu(Submenu),
    Right(RightTab),
    Dock(DockTab),
    Camera(CameraAction),
    Minimap,
    Focus,
    Select(Option<NodeId>),
    Commit(GraphTab, Revision, Edit),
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

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RightTab {
    #[default]
    Inspector,
    Palette,
    Library,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum DockTab {
    #[default]
    Diagnostics,
    References,
    Source,
    Debugger,
    Output,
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
    workspace: Workspace,
    collapsed: u8,
    snap: bool,
    symbol: Option<Symbol>,
    zoom: std::cell::Cell<u16>,
    selected: Option<NodeId>,
    menu: Option<Menu>,
    context: Option<crate::graph::ContextRequest>,
    clipboard: Option<NodeTemplate>,
    add_position: Option<Position>,
    submenu: Option<Submenu>,
    right: RightTab,
    dock: DockTab,
    camera: CameraRequest,
    minimap: bool,
    search: String,
    name: String,
    status: &'static str,
    explorer: bool,
    inspector: bool,
    diagnostics: bool,
}

impl Studio {
    fn new() -> Result<Self, GraphError> {
        let workspace = Workspace::new()?;
        let selected = workspace.session().graph().nodes().find(|node| node.kind() == Kind::SetHealth);
        let mut name = String::with_capacity(320);
        if let Some(node) = selected {
            name.push_str(node.title());
        }
        let selected = selected.map(visual::graph::Node::id);
        Ok(Self {
            workspace,
            collapsed: 0,
            snap: true,
            symbol: None,
            zoom: std::cell::Cell::new(100),
            selected,
            menu: None,
            context: None,
            clipboard: None,
            add_position: None,
            submenu: None,
            right: RightTab::Inspector,
            dock: DockTab::Source,
            camera: CameraRequest::default(),
            minimap: true,
            search: String::new(),
            name,
            status: "Sample document · Godot disconnected",
            explorer: true,
            inspector: true,
            diagnostics: true,
        })
    }

    fn session(&self) -> &Session {
        self.workspace.session()
    }

    fn select(&mut self, id: Option<NodeId>) {
        let id = id.filter(|id| self.session().graph().node(*id).is_some());
        self.selected = id;
        self.symbol = None;
        self.name.clear();
        if let Some(node) = id.and_then(|id| self.workspace.session().graph().node(id)) {
            self.name.push_str(node.title());
        }
    }

    fn commit(&mut self, revision: Revision, edit: Edit) {
        match self.workspace.session_mut().apply(revision, edit) {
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
            Message::Menu(_) | Message::Submenu(_) | Message::Search(_) | Message::Name(_)
        ) {
            self.menu = None;
            self.submenu = None;
        }
        self.context = None;
        let revision = self.session().revision();
        match message {
            Message::OpenContext(request) => {
                if request.tab == self.workspace.active && request.revision == revision {
                    self.select(request.target.node());
                    self.context = Some(request);
                } else {
                    self.status = GraphError::StaleRevision.message();
                }
            }
            Message::DismissPopup => {}
            Message::Reject(error) => self.status = error.message(),
            Message::Copy => self.copy_selection(false),
            Message::Cut => self.copy_selection(true),
            Message::Paste(position) => self.paste(position),
            Message::AddHere(position) => {
                self.add_position = Some(position);
                self.right = RightTab::Palette;
                self.inspector = true;
            }
            Message::OpenGraph(tab) | Message::CloseGraph(tab) => {
                let old = self.workspace.active;
                if matches!(message, Message::OpenGraph(_)) {
                    self.workspace.open(tab);
                } else {
                    self.workspace.close(tab);
                }
                if old != self.workspace.active {
                    self.select(None);
                    self.add_position = None;
                    self.camera.sequence = self.camera.sequence.saturating_add(1);
                    self.camera.action = CameraAction::FrameAll;
                }
            }
            Message::ToggleGroup(group) => self.collapsed ^= group.bit(),
            Message::InspectSymbol(symbol) => {
                self.select(None);
                self.symbol = Some(symbol);
                self.right = RightTab::Inspector;
                self.inspector = true;
            }
            Message::Snap => self.snap = !self.snap,
            Message::Menu(menu) => {
                self.menu = (self.menu != Some(menu)).then_some(menu);
                self.submenu = None;
            }
            Message::Submenu(menu) => {
                self.submenu = (self.submenu != Some(menu)).then_some(menu);
            }
            Message::Right(tab) => {
                self.add_position = None;
                self.right = tab;
                self.inspector = true;
            }
            Message::Dock(tab) => {
                self.dock = tab;
                self.diagnostics = true;
            }
            Message::Camera(action) => {
                if let Some(sequence) = self.camera.sequence.checked_add(1) {
                    self.camera = CameraRequest { sequence, action };
                } else {
                    self.status = GraphError::Exhausted.message();
                }
            }
            Message::Minimap => self.minimap = !self.minimap,
            Message::Focus => {
                let visible = !self.explorer && !self.inspector;
                self.explorer = visible;
                self.inspector = visible;
                self.diagnostics = visible;
            }
            Message::Select(id) => self.select(id),
            Message::Commit(tab, revision, edit) => {
                if tab == self.workspace.active {
                    self.commit(revision, edit);
                } else {
                    self.status = GraphError::StaleRevision.message();
                }
            }
            Message::SetTarget(_) | Message::SetEnabled(_) | Message::SetBreakpoint(_) => {
                if let Some(node) = self.selected.and_then(|id| self.session().graph().node(id)) {
                    let id = node.id();
                    let mut properties = node.properties();
                    match message {
                        Message::SetTarget(target) => properties.target = target,
                        Message::SetEnabled(enabled) => properties.enabled = enabled,
                        Message::SetBreakpoint(breakpoint) => properties.breakpoint = breakpoint,
                        _ => {}
                    }
                    self.commit(revision, Edit::Properties(id, properties));
                }
            }
            Message::Add(kind) => {
                let offset = i32::try_from(self.session().graph().nodes().count())
                    .map_or(0, |count| count.saturating_mul(12));
                let position = match self.add_position.take() {
                    Some(position) => position,
                    None => Position::new(100, 50 + offset),
                };
                self.commit(revision, Edit::Add(kind, position));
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
                    self.workspace.session_mut().undo(revision)
                } else {
                    self.workspace.session_mut().redo(revision)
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
