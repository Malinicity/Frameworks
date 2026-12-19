mod assist;
mod authoring;
mod build;
mod commands;
mod declare;
#[cfg(test)]
mod draft;
mod files;
mod frames;
mod keys;
mod menu;
mod run;
mod settings;
pub use selection::{Combine, Reach};
pub use wires::{Place, WireAct};
mod navigate;
mod selection;
mod symbols;
mod update;
mod view;
mod wires;
mod workspace;

pub use keys::shortcut;
pub use menu::{Command, MenuKey};
use symbols::Group;
pub use workspace::GraphTab;

const DOCK_SCROLL_ID: iced::advanced::widget::Id =
    iced::advanced::widget::Id::new("frameworks-dock-scroll");
use workspace::Workspace;

use crate::graph::{CameraAction, CameraRequest};
use crate::theme;
use iced::Element;
use iced::widget::{container, text};
use menu::Submenu;
use visual::graph::{Edit, Fragment, GraphError, Kind, NodeId, Position, Revision, Session};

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

#[derive(Clone, Copy, Debug)]
pub enum FrameAction {
    Rename,
    Focus,
    Delete,
    Contents,
    Membership(visual::graph::MembershipEdit),
}

#[derive(Clone, Debug)]
pub enum Message {
    Authoring(authoring::Msg),
    Build(build::Msg),
    Run(run::Msg),
    File(files::Action),
    Menu(Menu),
    MenuKey(MenuKey),
    Shortcut(Command),
    FocusCanvas,
    FocusStep(bool),
    FocusSearch,
    FocusPalette,
    BeginRename,
    CycleTab(bool),
    CycleGraph(bool),
    CycleNode(bool, bool),
    Nudge(crate::graph::Direction),
    AddFrame,
    FrameContext(GraphTab, Revision, visual::graph::FrameId, FrameAction),
    SelectFrame(GraphTab, Revision, visual::graph::FrameId),
    FrameCommit(
        GraphTab,
        Revision,
        visual::graph::FrameId,
        visual::graph::FrameRect,
    ),
    Copy,
    Cut,
    Paste(Option<Position>),
    AddHere(Position),
    Reject(GraphError),
    OpenContext(crate::graph::ContextRequest),
    DismissPopup,
    OpenGraph(GraphTab),
    GraphMenu(Option<GraphTab>),
    CloseGraph(GraphTab),
    ToggleGroup(Group),
    Declare(declare::Act),
    SetTarget(visual::graph::Target),
    SetEnabled(bool),
    SetBreakpoint(bool),
    Snap,
    Submenu(Submenu),
    Right(RightTab),
    Dock(DockTab),
    DockScroll(DockTab, GraphTab, u32),
    Camera(CameraAction),
    Minimap,
    Focus,
    Select(Option<NodeId>),
    SelectNode(GraphTab, Revision, NodeId, Combine),
    SelectAll,
    SelectLinked(Reach),
    SelectArea(GraphTab, Revision, iced::Rectangle, Combine),
    MoveGroup(GraphTab, Revision, NodeId, Position),
    DisconnectSelection,
    Arrange(crate::graph::Arrangement),
    Commit(GraphTab, Revision, Edit),
    Wire(WireAct),
    Nav(navigate::Nav),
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
    Contrast,
    Access(crate::access::Signal),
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
    Search,
}

pub enum App {
    Ready(Box<Studio>),
    Failed(GraphError),
}

impl App {
    pub fn new() -> (Self, iced::Task<Message>) {
        match Studio::new() {
            Ok(mut studio) => {
                let folder = std::env::current_dir().ok();
                let drafts = crate::storage::draft::directory();
                studio.preferences = drafts
                    .as_deref()
                    .and_then(std::path::Path::parent)
                    .map(|state| state.join("preferences.txt"));
                if let Some(file) = &studio.preferences {
                    studio.prefs = crate::storage::preferences::read(file);
                    crate::theme::set_contrast(studio.prefs.contrast);
                }
                studio.files = files::Files::new(folder, drafts);
                let recent = studio.load_recent();
                let scan = studio.scan_drafts(false);
                let sets = studio.recover_sets();
                (
                    Self::Ready(Box::new(studio)),
                    iced::Task::batch([recent, scan, sets]),
                )
            }
            Err(error) => (Self::Failed(error), iced::Task::none()),
        }
    }

    pub fn update(&mut self, message: Message) -> iced::Task<Message> {
        match self {
            Self::Ready(studio) => {
                let walk = match message {
                    Message::Access(_) => iced::Task::none(),
                    _ => studio.bridge.refresh(),
                };
                let task = studio.update(message);
                iced::Task::batch([task, studio.watch_drafts(), walk])
            }
            Self::Failed(_) => match message {
                Message::Access(crate::access::Signal::Opened(id)) => {
                    crate::access::open(id, Message::Access)
                }
                _ => iced::Task::none(),
            },
        }
    }

    pub fn subscription(&self) -> iced::Subscription<Message> {
        match self {
            Self::Ready(_) => iced::Subscription::batch([
                iced::event::listen_with(keys::unhandled),
                iced::window::open_events()
                    .map(|id| Message::Access(crate::access::Signal::Opened(id))),
                if crate::access::active() {
                    iced::event::listen_with(crate::access::stirred)
                } else {
                    iced::Subscription::none()
                },
                iced::window::close_requests()
                    .map(|_| Message::File(files::Action::Command(files::FileCommand::Exit))),
            ]),
            Self::Failed(_) => iced::window::open_events()
                .map(|id| Message::Access(crate::access::Signal::Opened(id))),
        }
    }

    pub fn view(&self) -> Element<'_, Message> {
        match self {
            Self::Ready(studio) => studio.view(),
            Self::Failed(error) => container(text(error.message()).color(theme::colors().red))
                .padding(24)
                .into(),
        }
    }
}

pub struct Studio {
    bridge: crate::access::Bridge,
    workspace: Workspace,
    files: files::Files,
    collapsed: u8,
    snap: bool,
    declarations: declare::Declarations,
    zoom: std::cell::Cell<u16>,
    selection: Vec<NodeId>,
    selected_frame: Option<visual::graph::FrameId>,
    menu: Option<Menu>,
    context: Option<crate::graph::ContextRequest>,
    offer: Option<wires::Offer>,
    travel: navigate::Travel,
    /// Copied nodes and the document they were copied from.
    clipboard: Option<(visual::document::DocumentId, Fragment)>,
    paste_offset: i32,
    /// Where interface preferences are kept, when there is a state folder.
    preferences: Option<std::path::PathBuf>,
    /// What the user chose, as stored there.
    prefs: crate::storage::preferences::Preferences,
    add_position: Option<Position>,
    /// The graph whose Explorer actions are unfolded.
    graph_menu: Option<GraphTab>,
    submenu: Option<Submenu>,
    /// The entry the keyboard is on, in the deepest open menu panel.
    menu_cursor: Option<usize>,
    right: RightTab,
    dock: DockTab,
    dock_scroll: u32,
    /// Numbers the engine checks of the preferences: an answer for a dialog
    /// that was closed or edited since is not taken.
    checks: u64,
    camera: CameraRequest,
    minimap: bool,
    search: String,
    name: String,
    name_error: Option<GraphError>,
    status: &'static str,
    build: build::State,
    authoring: authoring::State,
    run: run::State,
    explorer: bool,
    inspector: bool,
    diagnostics: bool,
}

impl Studio {
    fn new() -> Result<Self, GraphError> {
        let workspace = Workspace::new()?;
        let selected = workspace
            .session()
            .graph()
            .nodes()
            .find(|node| node.kind() == Kind::SetHealth);
        let mut name = String::with_capacity(320);
        if let Some(node) = selected {
            name.push_str(node.title());
        }
        let mut selection = Vec::new();
        selection
            .try_reserve_exact(workspace::NODE_RESERVE)
            .map_err(|_| GraphError::Capacity)?;
        selection.extend(selected.map(visual::graph::Node::id));
        Ok(Self {
            bridge: crate::access::Bridge::default(),
            workspace,
            files: files::Files::new(None, None),
            collapsed: 0,
            snap: true,
            declarations: declare::Declarations::default(),
            zoom: std::cell::Cell::new(100),
            selection,
            selected_frame: None,
            menu: None,
            context: None,
            offer: None,
            travel: navigate::Travel::default(),
            clipboard: None,
            paste_offset: commands::PASTE_STEP,
            preferences: None,
            prefs: crate::storage::preferences::Preferences::default(),
            add_position: None,
            graph_menu: None,
            submenu: None,
            menu_cursor: None,
            right: RightTab::Inspector,
            dock: DockTab::Source,
            dock_scroll: 0,
            checks: 0,
            camera: CameraRequest::default(),
            minimap: true,
            search: String::new(),
            name,
            name_error: None,
            status: "Sample document · Godot disconnected",
            build: build::State::new(),
            authoring: authoring::State::default(),
            run: run::State::new(),
            explorer: true,
            inspector: true,
            diagnostics: true,
        })
    }

    fn session(&self) -> &Session {
        self.workspace.session()
    }

    fn place(&mut self, kind: Kind, position: Position) {
        match self.workspace.place(kind, position) {
            Ok(id) => {
                self.select(id);
                self.status = "Edit accepted · document modified";
            }
            Err(error) => self.status = error.message(),
        }
    }

    fn commit(&mut self, revision: Revision, edit: Edit) {
        let rename = matches!(&edit, Edit::Rename(..));
        match self
            .workspace
            .edit()
            .and_then(|editing| editing.apply(revision, edit))
        {
            Ok(id) => {
                self.select(id);
                self.status = "Edit accepted · document modified";
            }
            Err(error) => {
                if rename {
                    self.refuse_rename(error);
                }
                self.status = error.message();
            }
        }
    }
}
