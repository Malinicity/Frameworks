mod assets;
mod assist;
mod authoring;
mod build;
mod commands;
mod contents;
mod create;
pub(crate) mod declare;
#[cfg(test)]
mod draft;
mod express;
mod fields;
mod files;
mod frames;
mod given;
mod help;
mod keys;
mod menu;
mod resource_tools;
mod run;
mod settings;
pub use given::{Asked, Msg as ValueMsg, Slot};
pub use selection::{Combine, Reach};
pub use wires::{Place, WireAct};
mod navigate;
mod reference;
mod selection;
mod symbols;
mod tabs;
mod trust;
mod update;
mod view;
mod wires;
mod workspace;

pub(crate) use build::{Making, told as exported};
pub(crate) use trust::may_run;

pub use keys::shortcut;
pub use menu::{Command, MenuKey};
use symbols::Group;
pub use tabs::DockTab;
pub use workspace::GraphTab;

/// How high one result of a search is.
const SEARCH_ROW: u32 = 30;
const DOCK_SCROLL_ID: iced::advanced::widget::Id =
    iced::advanced::widget::Id::new("frameworks-dock-scroll");
const SIDE_SCROLL_ID: iced::advanced::widget::Id =
    iced::advanced::widget::Id::new("frameworks-side-scroll");
use workspace::Workspace;

use crate::graph::{CameraAction, CameraRequest};
use crate::theme;
use iced::Element;
use iced::widget::{container, text};
use menu::Submenu;
use visual::graph::{Edit, GraphError, Kind, NodeId, Position, Revision, Session};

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
    Assets(assets::Msg),
    ResourceTools(resource_tools::Msg),
    Authoring(authoring::Msg),
    Build(build::Msg),
    Run(run::Msg),
    File(files::Action),
    Reference(reference::Msg),
    Menu(Menu),
    MenuKey(MenuKey),
    Shortcut(Command),
    FocusCanvas,
    /// A command of the canvas given while it has not the keyboard.
    Outside(Command),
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
    /// The Escape key, pressed where no field takes it.
    Escape,
    OpenGraph(GraphTab),
    GraphMenu(Option<GraphTab>),
    CloseGraph(GraphTab),
    ToggleGroup(Group),
    Declare(declare::Act),
    Content(contents::Msg),
    SetEnabled(bool),
    SetBreakpoint(bool),
    SetDevelopment(bool),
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
    /// Make what a held letter stands for, where the canvas was clicked.
    Create(GraphTab, Revision, crate::graph::Made, Position),
    Wire(WireAct),
    Given(given::Msg),
    Nav(navigate::Nav),
    Add(Kind),
    Delete,
    Duplicate,
    Undo,
    Redo,
    Search(String),
    Seek(String),
    Name(String),
    Rename,
    Inspector,
    Explorer,
    ResetWorkspace,
    Diagnostics,
    Validate,
    Aid(help::Aid),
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
                studio.preferences = crate::storage::preferences::file();
                if let Some(file) = &studio.preferences {
                    studio.prefs = crate::storage::preferences::read(file);
                    crate::theme::set_contrast(studio.prefs.contrast);
                }
                studio.files = files::Files::new(folder, drafts);
                let recent = studio.load_recent();
                let scan = studio.scan_drafts(false);
                let sets = studio.recover_sets();
                let settle = studio.settle_project();
                let reference = studio.load_reference();
                (
                    Self::Ready(Box::new(studio)),
                    iced::Task::batch([recent, scan, sets, settle, reference]),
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
                iced::Task::batch([task, studio.settle(), walk])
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
    /// The field with text that is not applied yet.
    written: Option<fields::Field>,
    contents: contents::State,
    zoom: std::cell::Cell<u16>,
    selection: Vec<NodeId>,
    selected_frame: Option<visual::graph::FrameId>,
    menu: Option<Menu>,
    context: Option<crate::graph::ContextRequest>,
    offer: Option<wires::Offer>,
    given: Option<given::Open>,
    travel: navigate::Travel,
    /// Copied nodes and the document they were copied from.
    clipboard: Option<visual::authoring::Copied>,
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
    /// Numbers what the open dialog asks for, such as the engine checks of the
    /// preferences: an answer for a dialog
    /// that was closed or edited since is not taken.
    checks: u64,
    resources: resource_tools::History,
    pending_batch: Option<resource_tools::Pending>,
    camera: CameraRequest,
    minimap: bool,
    /// What is typed above the nodes to place.
    search: String,
    /// What is typed above the tree of the project.
    sought: String,
    name: String,
    name_error: Option<GraphError>,
    status: &'static str,
    build: build::State,
    authoring: authoring::State,
    reference: reference::State,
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
            .find(|node| matches!(node.kind(), Kind::Set(_)));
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
            written: None,
            contents: contents::State::default(),
            zoom: std::cell::Cell::new(100),
            selection,
            selected_frame: None,
            menu: None,
            context: None,
            offer: None,
            given: None,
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
            resources: resource_tools::History::default(),
            pending_batch: None,
            camera: CameraRequest::default(),
            minimap: true,
            search: String::new(),
            sought: String::new(),
            name,
            name_error: None,
            status: "Sample document · Godot disconnected",
            build: build::State::new(),
            authoring: authoring::State::default(),
            reference: reference::State::default(),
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
