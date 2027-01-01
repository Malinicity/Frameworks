mod command;
mod context;
mod keyboard;
mod palette;
mod submenus;
#[cfg(test)]
mod tests;

use crate::graph::Arrangement;
pub use command::Command;
pub use keyboard::MenuKey;
#[cfg(test)]
pub(in crate::studio) use palette::Listed;
pub(in crate::studio) use palette::listed;
use std::borrow::Cow;
use submenus::subentries;

use super::assets::Sort;
use super::bindings::shown;
use super::declare::NewSymbol;
use super::files::{FileCommand as F, GraphCommand as GC};
use super::help::Aid;
use super::navigate::Go;
use super::resource_tools::tool_label;
use super::run::DebugView;
use super::view::{TITLE_HEIGHT, TITLE_PADDING};
use super::{DockTab, Menu, Message, Studio};
use crate::access::button;
use crate::{graph::CameraAction, theme};
use iced::widget::{column, container, opaque, row, scrollable, space, text};
use iced::{Element, Fill, Task};
use visual::authoring::Extraction;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Submenu {
    Export,
    Graphs,
    Align,
    Connections,
    Zoom,
    Select,
    RunTool,
}

/// A line of a menu. The keys shown beside a command are those it has now.
#[derive(Clone, Copy)]
enum Entry {
    Action(&'static str, Option<Command>),
    Group(&'static str, Submenu),
    Divider,
    /// The tool at this place of the last build, named when it is shown.
    Tool(usize),
}

impl Entry {
    const fn command(self) -> Option<Command> {
        match self {
            Self::Action(_, command) => command,
            Self::Tool(tool) => Some(Command::RunTool(tool)),
            Self::Group(..) | Self::Divider => None,
        }
    }
}

use Command as C;
use Entry::{Action as A, Divider as D, Group as G};

fn entries(menu: Menu) -> &'static [Entry] {
    match menu {
        Menu::File => &[
            A("New Project…", Some(C::File(F::NewProject))),
            A("New Document", Some(C::File(F::New))),
            A("New Sample Document", Some(C::File(F::NewSample))),
            A("Open Project…", Some(C::File(F::OpenProject))),
            A("Open Folder…", Some(C::File(F::OpenFolder))),
            A("Import Godot Project…", Some(C::File(F::ImportProject))),
            A("Import File…", Some(C::File(F::ImportFile))),
            A("Open Document…", Some(C::File(F::Open))),
            A("Open Recent…", Some(C::File(F::Recent))),
            A("Recover Unsaved Work…", Some(C::File(F::Recover))),
            A("Recover Interrupted Saves", Some(C::File(F::RecoverSaves))),
            D,
            A("Save", Some(C::File(F::Save))),
            A("Save All", Some(C::File(F::SaveAll))),
            A("Save As…", Some(C::File(F::SaveAs))),
            A("Set as Startup Document", Some(C::File(F::StartupDocument))),
            A("Revert to Saved…", Some(C::File(F::Revert))),
            A("Merge External Changes…", Some(C::File(F::Merge))),
            A("Compare with Saved", Some(C::File(F::Compare))),
            A("Compare with File…", Some(C::File(F::CompareWith))),
            D,
            G("Export", Submenu::Export),
            A("Project Settings…", Some(C::File(F::ProjectSettings))),
            A("Preferences…", Some(C::File(F::Preferences))),
            A("Close Tab", Some(C::CloseTab)),
            A("Close Document", Some(C::File(F::Close))),
            A("Close Project…", Some(C::File(F::CloseProject))),
            D,
            A("Exit", Some(C::File(F::Exit))),
        ],
        Menu::Edit => &[
            A("Undo", Some(C::Undo)),
            A("Redo", Some(C::Redo)),
            D,
            A("Cut", Some(C::Cut)),
            A("Copy", Some(C::Copy)),
            A("Paste", Some(C::Paste(None))),
            A("Duplicate", Some(C::Duplicate)),
            A("Delete", Some(C::Delete)),
            G("Select", Submenu::Select),
            D,
            A("Find…", Some(C::Find)),
            A("Command Palette…", Some(C::Aid(Aid::Commands))),
            A("Keyboard Shortcuts…", Some(C::Aid(Aid::Shortcuts))),
            A("Preferences…", Some(C::File(F::Preferences))),
        ],
        Menu::Graph => &[
            G("Graphs", Submenu::Graphs),
            A("Add Node…", Some(C::SearchPalette)),
            A("Add Constant…", Some(C::Declare(NewSymbol::Member))),
            A("Add Function…", Some(C::Declare(NewSymbol::Function))),
            A("Add Macro…", Some(C::Declare(NewSymbol::Macro))),
            A("Add Signal…", Some(C::Declare(NewSymbol::Signal(None)))),
            A("Add Math Expression…", Some(C::Formula)),
            A("Add Comment Frame", Some(C::AddFrame)),
            A(
                "Save Selection as Template…",
                Some(C::File(F::SaveTemplate)),
            ),
            A("Insert Template…", Some(C::File(F::InsertTemplate))),
            A("Insert Reroute", Some(C::Reroute { hovered: false })),
            D,
            A(
                "Collapse to Function…",
                Some(C::Extract(Extraction::Function)),
            ),
            A("Collapse to Macro…", Some(C::Extract(Extraction::Macro))),
            A("Expand Node", Some(C::Expand)),
            G("Align & Distribute", Submenu::Align),
            A("Auto Arrange", Some(C::Arrange(Arrangement::Auto))),
            A(
                "Frame Selection",
                Some(C::Camera(CameraAction::FrameSelection)),
            ),
            A("Frame All", Some(C::Camera(CameraAction::FrameAll))),
            G("Connections", Submenu::Connections),
            D,
            A("Validate Graph", Some(C::Validate)),
            A("Graph Settings…", Some(C::Graph(GC::Rename(None)))),
        ],
        Menu::Refactor => &[
            A("New Constant", Some(C::Declare(NewSymbol::Member))),
            A("New Function", Some(C::Declare(NewSymbol::Function))),
            D,
            A("Rename…", Some(C::Rename)),
            A("Find References", Some(C::Dock(DockTab::References))),
            A("Go to Definition", Some(C::Definition)),
            A("Go Back", Some(C::Go(Go::Back))),
            A("Go Forward", Some(C::Go(Go::Forward))),
            A("Find in All Graphs", Some(C::Go(Go::FindAll))),
            A("Change Signature…", Some(C::Definition)),
            A("Replace Node…", Some(C::Replace)),
            A("Extract Function…", Some(C::Extract(Extraction::Function))),
            A("Inline / Expand", Some(C::Expand)),
        ],
        Menu::Build => &[
            A("Check Graph", Some(C::Validate)),
            A("Compile", Some(C::Compile)),
            A("Build", Some(C::Build)),
            A("Cancel Build", Some(C::CancelBuild)),
            A("Write Game Content…", Some(C::File(F::WriteContent))),
            D,
            A("Show Generated Rust", Some(C::Dock(DockTab::Source))),
            A("Jump to Error Node", Some(C::JumpToErrors)),
            A("Build Settings…", Some(C::Aid(Aid::BuildSettings))),
        ],
        Menu::Debug => &[
            A("Run", Some(C::Run)),
            A("Stop", Some(C::StopRun)),
            A("Stop, Build and Run", Some(C::Rerun)),
            A("Pause", Some(C::PauseRun)),
            A("Continue", Some(C::ContinueRun)),
            D,
            A("Step Into", Some(C::StepInto)),
            A("Step Over", Some(C::StepOver)),
            A("Step Out", Some(C::StepOut)),
            A("Toggle Breakpoint", Some(C::ToggleBreakpoint)),
            A("Clear Breakpoints", Some(C::Aid(Aid::ClearBreakpoints))),
            A(
                "Enable All Breakpoints",
                Some(C::Aid(Aid::SwitchBreakpoints(true))),
            ),
            A(
                "Disable All Breakpoints",
                Some(C::Aid(Aid::SwitchBreakpoints(false))),
            ),
            A("Breakpoints…", Some(C::Debugger(DebugView::Breakpoints))),
            D,
            A("Watches…", Some(C::Debugger(DebugView::Execution))),
            A("Instances…", Some(C::Debugger(DebugView::Execution))),
            A("Call Stack", Some(C::Debugger(DebugView::Execution))),
            A("Async Trace…", Some(C::Debugger(DebugView::Trace))),
            A("Profiler…", Some(C::Debugger(DebugView::Profiler))),
        ],
        Menu::View => &[
            A("Project Explorer", Some(C::Explorer)),
            A("Inspector", Some(C::Inspector)),
            A("Diagnostics", Some(C::Dock(DockTab::Diagnostics))),
            A("Find References", Some(C::Dock(DockTab::References))),
            A("Generated Source", Some(C::Dock(DockTab::Source))),
            A("Debugger", Some(C::Dock(DockTab::Debugger))),
            A("Output", Some(C::Dock(DockTab::Output))),
            A("Timeline", Some(C::Dock(DockTab::Timeline))),
            A("Dialogue", Some(C::Dock(DockTab::Dialogue))),
            A("State Tree", Some(C::Dock(DockTab::StateTree))),
            A("Spatial Query", Some(C::Dock(DockTab::Query))),
            A("Widget", Some(C::Dock(DockTab::Widget))),
            A("State Machine", Some(C::Dock(DockTab::Animation))),
            A("Scene Composition", Some(C::Dock(DockTab::Scene))),
            A("Data Table", Some(C::Dock(DockTab::Table))),
            A("Bookmarks", Some(C::Go(Go::Marks))),
            A("Add Bookmark…", Some(C::Go(Go::Mark(None)))),
            A("Minimap", Some(C::Minimap)),
            A("Show Only Related Nodes", Some(C::Go(Go::Isolate))),
            A("Focus Mode", Some(C::Focus)),
            G("Zoom", Submenu::Zoom),
            A("Snap to Grid", Some(C::Snap)),
            A("Reset Workspace", Some(C::ResetWorkspace)),
            A("Dark High Contrast", Some(C::Contrast)),
        ],
        Menu::Tools => &[
            A("Godot Scene Picker…", Some(C::Assets(Sort::Scenes))),
            A("Resource Picker…", Some(C::Assets(Sort::Resources))),
            G("Run Tool", Submenu::RunTool),
            A("Tool History…", Some(C::ResourceTools)),
            A("Import Options…", Some(C::ImportOptions)),
            A("Sync Project Catalog", Some(C::SyncReference)),
            A("Update Engine Members", Some(C::UpdateMembers)),
            A("Dependency Inspector…", Some(C::Go(Go::Depends))),
            A("Validate Project", Some(C::Compile)),
            A("GAS_Core Browser…", Some(C::Go(Go::Rules))),
        ],
        Menu::Help => &[
            A("Documentation", Some(C::Aid(Aid::Manual))),
            A("Selected Node Help", Some(C::Aid(Aid::Node))),
            A("Keyboard Shortcuts…", Some(C::Aid(Aid::Shortcuts))),
            A("Report Issue…", Some(C::File(F::ReportIssue))),
            A("About Frameworks…", Some(C::Aid(Aid::About))),
            A("Environment Info…", Some(C::Aid(Aid::Environment))),
        ],
    }
}

impl Menu {
    /// Every name of the bar takes the width of the longest, so they stand
    /// evenly.
    pub(super) const fn width(self) -> f32 {
        74.0
    }

    pub(super) fn offset(self) -> f32 {
        f32::from(TITLE_PADDING)
            + Self::ALL
                .iter()
                .take_while(|menu| **menu != self)
                .map(|menu| menu.width())
                .sum::<f32>()
    }
}

/// The height of a line of a menu, and the list of tools, which the keyboard scrolls.
const LINE: u32 = 29;
const TOOLS_SCROLL_ID: iced::advanced::widget::Id = iced::advanced::widget::Id::new("run-tool");

impl Studio {
    /// Bring the line under the cursor into the list of tools, which may be longer than the window.
    fn follow_cursor(&self) -> Task<Message> {
        match (self.submenu, self.menu_cursor) {
            (Some(Submenu::RunTool), Some(at)) => {
                // Two lines are kept above it; each is followed by a gap of one.
                let above = at.saturating_sub(2) as f32 * (LINE + 1) as f32;
                let offset = iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: above };
                iced::widget::operation::scroll_to(TOOLS_SCROLL_ID, offset)
            }
            _ => Task::none(),
        }
    }

    /// A panel of `entries`; one given the most it may be high scrolls past that.
    fn entry_panel(
        &self,
        entries: &[Entry],
        cursor: Option<usize>,
        most: Option<f32>,
    ) -> Element<'_, Message> {
        let mut items = column![].spacing(1);
        let tools = self.offered_tools();
        for (index, entry) in entries.iter().enumerate() {
            let message = entry.command().and_then(|command| command.message(self));
            let (label, named, keys, message, selected) = match *entry {
                Entry::Divider => {
                    items = items.push(
                        container(space::horizontal())
                            .height(1)
                            .style(theme::divider),
                    );
                    continue;
                }
                Entry::Action(label, command) => (
                    Cow::Borrowed(label),
                    Some(label),
                    command.map_or_else(String::new, shown),
                    message,
                    false,
                ),
                // A tool has no keys, so the text it shows names it.
                Entry::Tool(tool) => (
                    Cow::Owned(tool_label(&tools, tool)),
                    None,
                    String::new(),
                    message,
                    false,
                ),
                Entry::Group(label, submenu) => (
                    Cow::Borrowed(label),
                    Some(label),
                    String::from("›"),
                    Some(Message::Submenu(submenu)),
                    self.submenu == Some(submenu),
                ),
            };
            let mut line = row![text(label).size(12)].align_y(iced::alignment::Vertical::Center);
            if !keys.is_empty() {
                line = line
                    .push(space::horizontal())
                    .push(text(keys).size(11).color(theme::colors().muted));
            }
            let mut entry = button(line);
            if let Some(name) = named {
                entry = entry.name(name);
            }
            items = items.push(
                entry
                    .width(Fill)
                    .height(LINE)
                    .padding([4, 8])
                    .style(if cursor == Some(index) {
                        |theme: &iced::Theme, status| theme::ringed(theme::selected(theme, status))
                    } else if selected {
                        theme::selected
                    } else {
                        theme::menu_row
                    })
                    .on_press_maybe(message),
            );
        }
        let items = match most {
            Some(most) => {
                let list = scrollable(items).id(TOOLS_SCROLL_ID);
                Element::from(container(list).max_height(most))
            }
            None => items.into(),
        };
        opaque(container(items).padding(5).width(258).style(theme::popup))
    }

    pub(super) fn menu_panel(&self, menu: Menu) -> Element<'_, Message> {
        let outer = match self.submenu {
            Some(_) => None,
            None => self.menu_cursor,
        };
        let mut panels = row![self.entry_panel(entries(menu), outer, None)].spacing(3);
        if let Some(submenu) = self.submenu {
            // A build has as many tools as it has; what is under the title bar is what shows.
            let below = self.sizes.window_height() - TITLE_HEIGHT as f32 - 20.0;
            let most = (submenu == Submenu::RunTool).then_some(below.max(LINE as f32));
            panels = panels.push(self.entry_panel(&self.nested(submenu), self.menu_cursor, most));
        }
        container(panels)
            .padding(iced::Padding {
                left: menu.offset(),
                ..Default::default()
            })
            .into()
    }
}
