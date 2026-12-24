mod command;
mod context;
mod keyboard;
mod palette;
mod submenus;

use crate::graph::Arrangement;
pub use command::Command;
pub use keyboard::MenuKey;
pub(in crate::studio) use palette::shortcuts;
use submenus::subentries;

use super::assets::Sort;
use super::declare::NewSymbol;
use super::files::{FileCommand as F, GraphCommand as GC};
use super::help::Aid;
use super::navigate::Go;
use super::run::DebugView;
use super::{DockTab, Menu, Message, Studio};
use crate::access::button;
use crate::{graph::CameraAction, theme};
use iced::widget::{column, container, opaque, row, space, text};
use iced::{Element, Fill};
use visual::authoring::Extraction;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Submenu {
    Export,
    Graphs,
    Align,
    Connections,
    Zoom,
    Select,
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
            A("New Project…", "", Some(C::File(F::NewProject))),
            A("New Document", "Ctrl+N", Some(C::File(F::New))),
            A("New Sample Document", "", Some(C::File(F::NewSample))),
            A("Open Project…", "", Some(C::File(F::OpenProject))),
            A("Open Folder…", "", Some(C::File(F::OpenFolder))),
            A("Import Godot Project…", "", Some(C::File(F::ImportProject))),
            A("Open Document…", "Ctrl+O", Some(C::File(F::Open))),
            A("Open Recent…", "", Some(C::File(F::Recent))),
            A("Recover Unsaved Work…", "", Some(C::File(F::Recover))),
            A(
                "Recover Interrupted Saves",
                "",
                Some(C::File(F::RecoverSaves)),
            ),
            D,
            A("Save", "Ctrl+S", Some(C::File(F::Save))),
            A("Save All", "Ctrl+Shift+S", Some(C::File(F::SaveAll))),
            A("Save As…", "Ctrl+Alt+S", Some(C::File(F::SaveAs))),
            A(
                "Set as Startup Document",
                "",
                Some(C::File(F::StartupDocument)),
            ),
            A("Revert to Saved…", "", Some(C::File(F::Revert))),
            A("Merge External Changes…", "", Some(C::File(F::Merge))),
            A("Compare with Saved", "", Some(C::File(F::Compare))),
            A("Compare with File…", "", Some(C::File(F::CompareWith))),
            D,
            G("Export", Submenu::Export),
            A("Project Settings…", "", None),
            A("Preferences…", "Ctrl+,", Some(C::File(F::Preferences))),
            A("Close Tab", "Ctrl+W", Some(C::CloseTab)),
            A("Close Document", "", Some(C::File(F::Close))),
            A("Close Project…", "", Some(C::File(F::CloseProject))),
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
            G("Select", Submenu::Select),
            D,
            A("Find…", "Ctrl+F", Some(C::Find)),
            A("Command Palette…", "", Some(C::Aid(Aid::Commands))),
            A("Keyboard Shortcuts…", "", Some(C::Aid(Aid::Shortcuts))),
            A("Preferences…", "", Some(C::File(F::Preferences))),
        ],
        Menu::Graph => &[
            G("Graphs", Submenu::Graphs),
            A("Add Node…", "Space", Some(C::SearchPalette)),
            A("Add Constant…", "", Some(C::Declare(NewSymbol::Member))),
            A("Add Function…", "", Some(C::Declare(NewSymbol::Function))),
            A("Add Macro…", "", Some(C::Declare(NewSymbol::Macro))),
            A("Add Signal…", "", Some(C::Declare(NewSymbol::Signal(None)))),
            A("Add Math Expression…", "", Some(C::Formula)),
            A("Add Comment Frame", "C", Some(C::AddFrame)),
            A(
                "Save Selection as Template…",
                "",
                Some(C::File(F::SaveTemplate)),
            ),
            A("Insert Template…", "", Some(C::File(F::InsertTemplate))),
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
            A("Auto Arrange", "", Some(C::Arrange(Arrangement::Auto))),
            A(
                "Frame Selection",
                "",
                Some(C::Camera(CameraAction::FrameSelection)),
            ),
            A("Frame All", "", Some(C::Camera(CameraAction::FrameAll))),
            G("Connections", Submenu::Connections),
            D,
            A("Validate Graph", "", Some(C::Validate)),
            A("Graph Settings…", "", Some(C::Graph(GC::Rename(None)))),
        ],
        Menu::Refactor => &[
            A(
                "New Constant",
                "Ctrl+Shift+E",
                Some(C::Declare(NewSymbol::Member)),
            ),
            A(
                "New Function",
                "Ctrl+Shift+U",
                Some(C::Declare(NewSymbol::Function)),
            ),
            D,
            A("Rename…", "", Some(C::Rename)),
            A(
                "Find References",
                "Shift+F12",
                Some(C::Dock(DockTab::References)),
            ),
            A("Go to Definition", "F12", Some(C::Definition)),
            A("Go Back", "Alt+Left", Some(C::Go(Go::Back))),
            A("Go Forward", "Alt+Right", Some(C::Go(Go::Forward))),
            A(
                "Find in All Graphs",
                "Ctrl+Shift+F",
                Some(C::Go(Go::FindAll)),
            ),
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
            A("Compile", "Ctrl+B", Some(C::Compile)),
            A("Build", "", Some(C::Build)),
            A("Cancel Build", "", Some(C::CancelBuild)),
            A("Write Game Content…", "", Some(C::File(F::WriteContent))),
            D,
            A("Show Generated Rust", "", Some(C::Dock(DockTab::Source))),
            A("Jump to Error Node", "", Some(C::JumpToErrors)),
            A("Build Settings…", "", None),
        ],
        Menu::Debug => &[
            A("Run", "F5", Some(C::Run)),
            A("Stop", "Shift+F5", Some(C::StopRun)),
            A("Pause", "F6", Some(C::PauseRun)),
            A("Continue", "", Some(C::ContinueRun)),
            D,
            A("Step Into", "F11", Some(C::StepInto)),
            A("Step Over", "F8", Some(C::StepOver)),
            A("Step Out", "Shift+F11", Some(C::StepOut)),
            A("Toggle Breakpoint", "F9", Some(C::ToggleBreakpoint)),
            A("Clear Breakpoints", "", Some(C::Aid(Aid::ClearBreakpoints))),
            A(
                "Enable All Breakpoints",
                "",
                Some(C::Aid(Aid::SwitchBreakpoints(true))),
            ),
            A(
                "Disable All Breakpoints",
                "",
                Some(C::Aid(Aid::SwitchBreakpoints(false))),
            ),
            A(
                "Breakpoints…",
                "",
                Some(C::Debugger(DebugView::Breakpoints)),
            ),
            D,
            A("Watches…", "", Some(C::Debugger(DebugView::Execution))),
            A("Instances…", "", Some(C::Debugger(DebugView::Execution))),
            A("Call Stack", "", Some(C::Debugger(DebugView::Execution))),
            A("Async Trace…", "", Some(C::Debugger(DebugView::Trace))),
            A("Profiler…", "", Some(C::Debugger(DebugView::Profiler))),
        ],
        Menu::View => &[
            A("Project Explorer", "", Some(C::Explorer)),
            A("Inspector", "", Some(C::Inspector)),
            A("Diagnostics", "", Some(C::Dock(DockTab::Diagnostics))),
            A("Find References", "", Some(C::Dock(DockTab::References))),
            A("Generated Source", "", Some(C::Dock(DockTab::Source))),
            A("Debugger", "", Some(C::Dock(DockTab::Debugger))),
            A("Output", "", Some(C::Dock(DockTab::Output))),
            A("Timeline", "", Some(C::Dock(DockTab::Timeline))),
            A("Dialogue", "", Some(C::Dock(DockTab::Dialogue))),
            A("State Tree", "", Some(C::Dock(DockTab::StateTree))),
            A("Spatial Query", "", Some(C::Dock(DockTab::Query))),
            A("Widget", "", Some(C::Dock(DockTab::Widget))),
            A("State Machine", "", Some(C::Dock(DockTab::Animation))),
            A("Scene Composition", "", Some(C::Dock(DockTab::Scene))),
            A("Data Table", "", Some(C::Dock(DockTab::Table))),
            A("Bookmarks", "", Some(C::Go(Go::Marks))),
            A("Add Bookmark…", "", Some(C::Go(Go::Mark(None)))),
            A("Minimap", "", Some(C::Minimap)),
            A("Show Only Related Nodes", "", Some(C::Go(Go::Isolate))),
            A("Focus Mode", "", Some(C::Focus)),
            G("Zoom", Submenu::Zoom),
            A("Snap to Grid", "", Some(C::Snap)),
            A("Reset Workspace", "", Some(C::ResetWorkspace)),
            A("Dark High Contrast", "", Some(C::Contrast)),
        ],
        Menu::Tools => &[
            A("Godot Scene Picker…", "", Some(C::Assets(Sort::Scenes))),
            A("Resource Picker…", "", Some(C::Assets(Sort::Resources))),
            A("Resource Tools…", "", Some(C::ResourceTools)),
            A("Sync Project Catalog", "", Some(C::SyncReference)),
            A("Update Engine Members", "", Some(C::UpdateMembers)),
            A("Dependency Inspector…", "", Some(C::Go(Go::Depends))),
            A("Validate Project", "", Some(C::Compile)),
            A("GAS_Core Browser…", "", Some(C::Go(Go::Rules))),
        ],
        Menu::Help => &[
            A("Documentation", "F1", Some(C::Aid(Aid::Node))),
            A("Keyboard Shortcuts…", "", Some(C::Aid(Aid::Shortcuts))),
            A("Report Issue…", "", None),
            A("About Frameworks…", "", Some(C::Aid(Aid::About))),
            A("Environment Info…", "", Some(C::Aid(Aid::Environment))),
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
                .name(label)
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
