mod context;
mod keyboard;
mod submenus;

pub use keyboard::MenuKey;
use submenus::subentries;

use super::declare::{Act, NewSymbol};
use super::files::{Action as FileAction, FileCommand as F, GraphCommand as GC};
use super::{DockTab, Menu, Message, RightTab, Studio};
use crate::{
    graph::{Arrangement, CameraAction},
    theme,
};
use iced::widget::{button, column, container, opaque, row, space, text};
use iced::{Element, Fill};
use visual::authoring::Extraction;
use visual::graph::{DisconnectScope, Edit, Endpoint, Position};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Submenu {
    Export,
    Graphs,
    Align,
    Connections,
    Zoom,
}

#[derive(Clone, Copy, Debug)]
pub enum Command {
    File(F),
    Graph(GC),
    Contrast,
    NewVariable,
    NewFunction,
    Declare(NewSymbol),
    Extract(Extraction),
    Expand,
    Replace,
    Definition,
    Undo,
    Copy,
    Cut,
    Paste(Option<Position>),
    AddHere(Position),
    Unlink(Endpoint, Endpoint),
    DisconnectAll(DisconnectScope),
    DisconnectSelected,
    SelectAll,
    Find,
    SearchPalette,
    AddFrame,
    Frame(visual::graph::FrameId, super::FrameAction),
    CycleTab(bool),
    CycleGraph(bool),
    CycleNode { reverse: bool, extend: bool },
    ConnectPins,
    MenuBar,
    Nudge(crate::graph::Direction),
    Arrange(Arrangement),
    ToggleEnabled,
    ToggleBreakpoint,
    CloseTab,
    Snap,
    Redo,
    Duplicate,
    Delete,
    Rename,
    Validate,
    Palette,
    Explorer,
    Inspector,
    Dock(DockTab),
    Minimap,
    Focus,
    Camera(CameraAction),
    About,
}

impl Command {
    pub(super) fn message(self, studio: &Studio) -> Option<Message> {
        let selected = !studio.selection.is_empty();
        match self {
            Self::File(command @ (F::Revert | F::Merge)) => studio
                .workspace
                .document()
                .and_then(|document| document.path())
                .map(|_| Message::File(FileAction::Command(command))),
            Self::File(command) => Some(Message::File(FileAction::Command(command))),
            Self::Graph(command) => Some(Message::File(FileAction::Graph(command))),
            Self::Contrast => Some(Message::Contrast),
            Self::NewVariable => Some(Message::Declare(Act::Create(NewSymbol::Member))),
            Self::NewFunction => Some(Message::Declare(Act::Create(NewSymbol::Function))),
            Self::Definition => Some(Message::Declare(Act::Definition)),
            Self::Declare(kind) => Some(Message::Declare(Act::Create(kind))),
            Self::Extract(into) => selected.then_some(Message::Declare(Act::Extract(into))),
            Self::Expand => selected.then_some(Message::Declare(Act::Expand)),
            Self::Replace => selected.then_some(Message::Declare(Act::Replace)),
            Self::Copy => selected.then_some(Message::Copy),
            Self::Cut => selected.then_some(Message::Cut),
            Self::Paste(position) => studio
                .clipboard
                .is_some()
                .then_some(Message::Paste(position)),
            Self::AddHere(position) => Some(Message::AddHere(position)),
            Self::Unlink(from, to) => studio
                .session()
                .graph()
                .edges()
                .any(|link| link.from == from && link.to == to)
                .then_some(Message::Commit(
                    studio.workspace.active,
                    studio.session().revision(),
                    Edit::Unlink(from, to),
                )),
            Self::DisconnectAll(scope) => studio
                .session()
                .graph()
                .edges()
                .any(|link| scope.contains(&link))
                .then_some(Message::Commit(
                    studio.workspace.active,
                    studio.session().revision(),
                    Edit::DisconnectAll(scope),
                )),
            Self::DisconnectSelected => studio
                .session()
                .graph()
                .edges()
                .any(|link| {
                    studio.selection.binary_search(&link.from.node).is_ok()
                        || studio.selection.binary_search(&link.to.node).is_ok()
                })
                .then_some(Message::DisconnectSelection),
            Self::SelectAll => Some(Message::SelectAll),
            Self::Find => Some(Message::FocusSearch),
            Self::SearchPalette => Some(Message::FocusPalette),
            Self::AddFrame => Some(Message::AddFrame),
            Self::Frame(id, action) => {
                studio
                    .frame_action_available(id, action)
                    .then_some(Message::FrameContext(
                        studio.workspace.active,
                        studio.session().revision(),
                        id,
                        action,
                    ))
            }
            Self::CycleTab(reverse) => Some(Message::CycleTab(reverse)),
            Self::MenuBar => Some(Message::MenuKey(MenuKey::Open)),
            Self::CycleGraph(reverse) => Some(Message::CycleGraph(reverse)),
            Self::CycleNode { reverse, extend } => Some(Message::CycleNode(reverse, extend)),
            Self::ConnectPins => {
                (studio.selection.len() == 2).then_some(Message::File(FileAction::OfferConnections))
            }
            Self::Nudge(direction) => selected.then_some(Message::Nudge(direction)),
            Self::Arrange(arrangement) => (studio.selection.len() >= arrangement.minimum())
                .then_some(Message::Arrange(arrangement)),
            Self::ToggleEnabled => studio
                .selected()
                .and_then(|id| studio.session().graph().node(id))
                .map(|node| Message::SetEnabled(!node.properties().enabled)),
            Self::ToggleBreakpoint => studio
                .selected()
                .and_then(|id| studio.session().graph().node(id))
                .map(|node| Message::SetBreakpoint(!node.properties().breakpoint)),
            Self::CloseTab => Some(Message::CloseGraph(studio.workspace.active)),
            Self::Snap => Some(Message::Snap),
            Self::Undo => studio.workspace.can_undo().then_some(Message::Undo),
            Self::Redo => studio.workspace.can_redo().then_some(Message::Redo),
            Self::Duplicate => selected.then_some(Message::Duplicate),
            Self::Delete => {
                (selected || studio.selected_frame.is_some()).then_some(Message::Delete)
            }
            Self::Rename => (studio.selected().is_some() || studio.selected_frame.is_some())
                .then_some(Message::BeginRename),
            Self::Validate => Some(Message::Validate),
            Self::Palette => Some(Message::Right(RightTab::Palette)),
            Self::Explorer => Some(Message::Explorer),
            Self::Inspector => Some(Message::Inspector),
            Self::Dock(tab) => Some(Message::Dock(tab)),
            Self::Minimap => Some(Message::Minimap),
            Self::Focus => Some(Message::Focus),
            Self::Camera(action) => Some(Message::Camera(action)),
            Self::About => Some(Message::About),
        }
    }
}

#[derive(Clone, Copy)]
enum Entry {
    Action(&'static str, &'static str, Option<Command>),
    Group(&'static str, Submenu),
    Divider,
}

use Command as C;
use Entry::{Action as A, Divider as D, Group as G};

fn entries(menu: Menu) -> &'static [Entry] {
    match menu {
        Menu::File => &[
            A("New Project…", "", None),
            A("New Document", "Ctrl+N", Some(C::File(F::New))),
            A("New Sample Document", "", Some(C::File(F::NewSample))),
            A("Open Document…", "Ctrl+O", Some(C::File(F::Open))),
            A("Open Recent…", "", Some(C::File(F::Recent))),
            A("Recover Unsaved Work…", "", Some(C::File(F::Recover))),
            D,
            A("Save", "Ctrl+S", Some(C::File(F::Save))),
            A("Save All", "Ctrl+Shift+S", Some(C::File(F::SaveAll))),
            A("Save As…", "Ctrl+Alt+S", Some(C::File(F::SaveAs))),
            A("Revert to Saved…", "", Some(C::File(F::Revert))),
            A("Merge External Changes…", "", Some(C::File(F::Merge))),
            D,
            G("Export", Submenu::Export),
            A("Project Settings…", "", None),
            A("Preferences…", "Ctrl+,", None),
            A("Close Tab", "Ctrl+W", Some(C::CloseTab)),
            A("Close Document", "", Some(C::File(F::Close))),
            A("Close Project…", "", None),
            D,
            A("Exit", "Alt+F4", Some(C::File(F::Exit))),
        ],
        Menu::Edit => &[
            A("Undo", "Ctrl+Z", Some(C::Undo)),
            A("Redo", "Ctrl+Shift+Z", Some(C::Redo)),
            D,
            A("Cut", "Ctrl+X", Some(C::Cut)),
            A("Copy", "Ctrl+C", Some(C::Copy)),
            A("Paste", "Ctrl+V", Some(C::Paste(None))),
            A("Duplicate", "Ctrl+D", Some(C::Duplicate)),
            A("Delete", "Del", Some(C::Delete)),
            A("Select All", "Ctrl+A", Some(C::SelectAll)),
            D,
            A("Find…", "Ctrl+F", Some(C::Find)),
            A("Command Palette…", "", None),
            A("Keyboard Shortcuts…", "", None),
            A("Preferences…", "", None),
        ],
        Menu::Graph => &[
            G("Graphs", Submenu::Graphs),
            A("Add Node…", "Space", Some(C::SearchPalette)),
            A("Add Variable…", "", Some(C::NewVariable)),
            A("Add Function…", "", Some(C::NewFunction)),
            A("Add Macro…", "", Some(C::Declare(NewSymbol::Macro))),
            A("Add Signal…", "", Some(C::Declare(NewSymbol::Signal(None)))),
            A("Add Comment Frame", "C", Some(C::AddFrame)),
            A("Insert Reroute", "R", None),
            D,
            A(
                "Collapse to Function…",
                "",
                Some(C::Extract(Extraction::Function)),
            ),
            A(
                "Collapse to Macro…",
                "",
                Some(C::Extract(Extraction::Macro)),
            ),
            A("Expand Node", "", Some(C::Expand)),
            G("Align & Distribute", Submenu::Align),
            A("Auto Arrange", "", None),
            A(
                "Frame Selection",
                "",
                Some(C::Camera(CameraAction::FrameSelection)),
            ),
            A("Frame All", "", Some(C::Camera(CameraAction::FrameAll))),
            G("Connections", Submenu::Connections),
            D,
            A("Validate Graph", "", Some(C::Validate)),
            A("Graph Settings…", "", None),
        ],
        Menu::Refactor => &[
            A("New Variable", "Ctrl+Shift+E", Some(C::NewVariable)),
            A("New Function", "Ctrl+Shift+F", Some(C::NewFunction)),
            D,
            A("Rename…", "", Some(C::Rename)),
            A(
                "Find References",
                "Shift+F12",
                Some(C::Dock(DockTab::References)),
            ),
            A("Go to Definition", "F12", Some(C::Definition)),
            A("Change Signature…", "", Some(C::Definition)),
            A("Replace Node…", "", Some(C::Replace)),
            A(
                "Extract Function…",
                "",
                Some(C::Extract(Extraction::Function)),
            ),
            A("Inline / Expand", "", Some(C::Expand)),
        ],
        Menu::Build => &[
            A("Check Graph", "", Some(C::Validate)),
            A("Compile", "Ctrl+B", None),
            A("Build Debug", "", None),
            A("Build Release", "", None),
            A("Cancel Build", "", None),
            D,
            A("Show Generated Rust", "", Some(C::Dock(DockTab::Source))),
            A("Build Settings…", "", None),
        ],
        Menu::Debug => &[
            A("Run", "F5", None),
            A("Stop", "Shift+F5", None),
            A("Pause", "F6", None),
            A("Continue", "", None),
            D,
            A("Step Into", "F11", None),
            A("Step Over", "F10", None),
            A("Step Out", "Shift+F11", None),
            A("Toggle Breakpoint", "F9", Some(C::ToggleBreakpoint)),
            A("Clear Breakpoints", "", None),
            D,
            A("Watches…", "", None),
            A("Instances…", "", None),
            A("Call Stack", "", None),
            A("Profiler…", "", None),
        ],
        Menu::View => &[
            A("Project Explorer", "", Some(C::Explorer)),
            A("Inspector", "", Some(C::Inspector)),
            A("Diagnostics", "", Some(C::Dock(DockTab::Diagnostics))),
            A("Find References", "", Some(C::Dock(DockTab::References))),
            A("Generated Source", "", Some(C::Dock(DockTab::Source))),
            A("Debugger", "", Some(C::Dock(DockTab::Debugger))),
            A("Output", "", Some(C::Dock(DockTab::Output))),
            A("Minimap", "", Some(C::Minimap)),
            A("Focus Mode", "", Some(C::Focus)),
            G("Zoom", Submenu::Zoom),
            A("Snap to Grid", "", Some(C::Snap)),
            A("Reset Workspace", "", None),
            A("Dark High Contrast", "", Some(C::Contrast)),
        ],
        Menu::Tools => &[
            A("Godot Scene Picker…", "", None),
            A("Resource Picker…", "", None),
            A("Open in Godot…", "", None),
            A("Sync Project Catalog", "", None),
            A("Dependency Inspector…", "", None),
            A("Validate Project", "", None),
            A("GAS_Core Browser…", "", None),
            A("Connection Settings…", "", None),
        ],
        Menu::Help => &[
            A("Documentation", "F1", None),
            A("Keyboard Shortcuts…", "", None),
            A("Report Issue…", "", None),
            A("About Frameworks…", "", Some(C::About)),
            A("Environment Info…", "", None),
        ],
    }
}

impl Menu {
    pub(super) const fn width(self) -> f32 {
        match self {
            Self::File | Self::Edit | Self::View | Self::Help => 48.0,
            Self::Graph | Self::Build | Self::Tools => 58.0,
            Self::Refactor => 74.0,
            Self::Debug => 62.0,
        }
    }

    pub(super) fn offset(self) -> f32 {
        210.0
            + Self::ALL
                .iter()
                .take_while(|menu| **menu != self)
                .map(|menu| menu.width())
                .sum::<f32>()
    }
}

impl Studio {
    fn entry_panel(&self, entries: &[Entry], cursor: Option<usize>) -> Element<'_, Message> {
        let mut items = column![].spacing(1);
        for (index, entry) in entries.iter().enumerate() {
            let (label, shortcut, message, selected) = match *entry {
                Entry::Divider => {
                    items = items.push(
                        container(space::horizontal())
                            .height(1)
                            .style(theme::divider),
                    );
                    continue;
                }
                Entry::Action(label, shortcut, command) => (
                    label,
                    shortcut,
                    command.and_then(|command| command.message(self)),
                    false,
                ),
                Entry::Group(label, submenu) => (
                    label,
                    "›",
                    Some(Message::Submenu(submenu)),
                    self.submenu == Some(submenu),
                ),
            };
            items = items.push(
                button(
                    row![
                        text(label).size(12),
                        space::horizontal(),
                        text(shortcut).size(11).color(theme::colors().muted),
                    ]
                    .align_y(iced::alignment::Vertical::Center),
                )
                .width(Fill)
                .height(29)
                .padding([4, 8])
                .style(if cursor == Some(index) {
                    |theme: &iced::Theme, status| theme::ringed(theme::selected(theme, status))
                } else if selected {
                    theme::selected
                } else {
                    theme::flat
                })
                .on_press_maybe(message),
            );
        }
        opaque(container(items).padding(5).width(258).style(theme::popup))
    }

    pub(super) fn menu_panel(&self, menu: Menu) -> Element<'_, Message> {
        let outer = match self.submenu {
            Some(_) => None,
            None => self.menu_cursor,
        };
        let mut panels = row![self.entry_panel(entries(menu), outer)].spacing(3);
        if let Some(submenu) = self.submenu {
            panels = panels.push(self.entry_panel(subentries(submenu), self.menu_cursor));
        }
        container(panels)
            .padding(iced::Padding {
                left: menu.offset(),
                ..Default::default()
            })
            .into()
    }
}
