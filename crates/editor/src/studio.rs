mod abilities;
mod app;
mod assets;
mod assist;
mod authoring;
mod bindings;
mod build;
mod commands;
mod contents;
mod create;
pub(crate) mod declare;
mod designer;
#[cfg(test)]
mod draft;
mod express;
mod fields;
mod files;
mod frames;
mod given;
mod help;
mod import_file;
mod import_options;
mod keys;
mod menu;
pub(crate) mod node_palette;
mod resource_tools;
mod run;
mod settings;
pub use given::{Asked, Msg as ValueMsg, Slot};
pub use selection::{Combine, Reach};
pub use wires::{Place, WireAct};
mod navigate;
mod privacy;
mod project_settings;
mod reference;
mod resize;
mod selection;
mod symbols;
mod tabs;
mod trust;
mod update;
mod view;
mod welcome;
mod wires;
mod workspace;

pub(crate) use assets::{delete_assets, listed_assets};
pub(crate) use authoring::requirements;
pub(crate) use build::missing;
pub(crate) use build::project::{Folder, class_name};
#[cfg(test)]
pub(crate) use build::tests::gates::generation as written_generation;
pub(crate) use build::{Consent, Making, Target, listed_changes, told as exported};
pub(crate) use files::Diff;
pub(crate) use navigate::{matching, named};
pub(crate) use project_settings::{Asked as AskedSettings, Kept, change_settings, shown_settings};
pub(crate) use reference::{offers, sync_catalog};
pub(crate) use resource_tools::{History as Applied, Replayed};
#[cfg(test)]
pub(crate) use run::WATCHED;
pub(crate) use run::{
    Call, Ending, Failed, Plan, Played, Point, Reading, UserData, picture_folder, ready,
};
pub(crate) use trust::granted;
pub(crate) use welcome::new_project;

pub use app::App;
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

#[derive(Clone, Copy, Debug, PartialEq)]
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
    ImportOptions(import_options::Msg),
    ImportFile(import_file::Msg),
    Authoring(authoring::Msg),
    Build(build::Msg),
    Resize(resize::Msg),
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
    /// The window was returned to: modules may have been written elsewhere.
    ReadModules,
    Declare(declare::Act),
    Content(contents::Msg),
    Designer(designer::Msg),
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
    /// `Enter` in the palette's search.
    AddFirst,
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

pub struct Studio {
    bridge: crate::access::Bridge,
    hub: welcome::Hub,
    workspace: Workspace,
    files: files::Files,
    collapsed: u8,
    /// The handwritten modules of the project, as last read from its folder.
    modules: Vec<String>,
    snap: bool,
    declarations: declare::Declarations,
    /// The field with text that is not applied yet.
    written: Option<fields::Field>,
    contents: contents::State,
    designer: designer::State,
    zoom: std::cell::Cell<u16>,
    /// Kept by the canvas as the pointer moves over its wires.
    pointed: std::cell::Cell<Option<crate::graph::Pointed>>,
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
    /// What that file must still hold to be written, or why it is not written.
    preferences_expected: Result<crate::storage::Expect, &'static str>,
    /// What the user chose, as stored there.
    prefs: crate::storage::preferences::Preferences,
    /// Whether that project is the one in use. A remembered root is not until it
    /// is selected, and this is never stored.
    project_active: bool,
    /// Whether this session of the project is in Safe Mode whatever the grants
    /// say. Its workers hold it too, to set it when a check of theirs fails.
    withheld: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// The root `FRAMEWORKS_PROJECT` named when the editor started.
    named_project: Option<std::path::PathBuf>,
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
    /// The look for files that arrived in the project.
    intake: assets::intake::Intake,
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
    sizes: resize::Sizes,
    /// Folders a test made for this window, removed with it.
    #[cfg(test)]
    scratch: Vec<crate::storage::tests::Scratch>,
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
            hub: welcome::Hub::default(),
            workspace,
            files: files::Files::new(None, None),
            collapsed: 0,
            modules: Vec::new(),
            snap: true,
            declarations: declare::Declarations::default(),
            written: None,
            contents: contents::State::default(),
            designer: designer::State::default(),
            zoom: std::cell::Cell::new(100),
            pointed: std::cell::Cell::default(),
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
            preferences_expected: Ok(crate::storage::Expect::Absent),
            prefs: crate::storage::preferences::Preferences::default(),
            project_active: false,
            withheld: std::sync::Arc::default(),
            named_project: None,
            add_position: None,
            graph_menu: None,
            submenu: None,
            menu_cursor: None,
            right: RightTab::Inspector,
            dock: DockTab::Source,
            dock_scroll: 0,
            checks: 0,
            resources: resource_tools::History::default(),
            intake: assets::intake::Intake::default(),
            pending_batch: None,
            camera: CameraRequest::default(),
            minimap: true,
            search: String::new(),
            sought: String::new(),
            name,
            name_error: None,
            status: welcome::SAMPLE,
            build: build::State::new(),
            authoring: authoring::State::default(),
            reference: reference::State::default(),
            run: run::State::new(),
            explorer: true,
            inspector: true,
            diagnostics: true,
            sizes: resize::Sizes::default(),
            #[cfg(test)]
            scratch: Vec::new(),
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
