//! What a menu entry or a shortcut can ask for, and the message it becomes.

use crate::graph::{Arrangement, CameraAction};
use crate::studio::assets::Msg as Asset;
use crate::studio::build::{Event, Msg};
use crate::studio::declare::{Act, NewSymbol};
use crate::studio::files::{Action as FileAction, FileCommand as F, GraphCommand as GC};
use crate::studio::menu::MenuKey;
use crate::studio::navigate::Go;
use crate::studio::run;
use crate::studio::{DockTab, Message, RightTab, Studio};
use visual::authoring::Extraction;
use visual::graph::{DisconnectScope, Edit, Endpoint, Position};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    File(F),
    Graph(GC),
    Contrast,
    JumpToErrors,
    Go(Go),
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
    SelectLinked(crate::studio::Reach),
    /// Split the wire the pointer rested on. The key asks for one that is
    /// still under the pointer; the menu, which takes the pointer away, does not.
    Reroute {
        hovered: bool,
    },
    Wire(crate::studio::WireAct),
    Find,
    SearchPalette,
    AddFrame,
    /// Nodes made from a formula typed as text.
    Formula,
    Frame(visual::graph::FrameId, crate::studio::FrameAction),
    CycleTab(bool),
    CycleGraph(bool),
    CycleNode {
        reverse: bool,
        extend: bool,
    },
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
    SyncReference,
    UpdateMembers,
    Assets(crate::studio::assets::Sort),
    ResourceTools,
    ImportOptions,
    /// Run the tool at this place of the last build.
    RunTool(usize),
    Compile,
    Build,
    CancelBuild,
    Export(builder::Profile),
    Run,
    StopRun,
    /// Run again with what the documents say now.
    Rerun,
    PauseRun,
    ContinueRun,
    StepOver,
    StepInto,
    StepOut,
    Palette,
    Explorer,
    Inspector,
    ResetWorkspace,
    Dock(DockTab),
    /// The debugger tab, on one of what it shows.
    Debugger(run::DebugView),
    Minimap,
    Focus,
    Camera(CameraAction),
    Aid(crate::studio::help::Aid),
}

impl Command {
    pub(in crate::studio) fn message(self, studio: &Studio) -> Option<Message> {
        let selected = !studio.selection.is_empty();
        match self {
            Self::File(command @ (F::Revert | F::Merge)) => studio
                .workspace
                .document()
                .and_then(|document| document.path())
                .map(|_| Message::File(FileAction::Command(command))),
            Self::File(command @ F::RecoverSaves) => studio
                .unfinished_saves()
                .offered()
                .then_some(Message::File(FileAction::Command(command))),
            Self::File(command @ F::ProjectSettings) => studio
                .project_path()
                .map(|_| Message::File(FileAction::Command(command))),
            Self::File(command @ F::ExportSource) => studio
                .build
                .generated
                .is_some()
                .then_some(Message::File(FileAction::Command(command))),
            Self::File(command @ F::SaveTemplate) => {
                selected.then_some(Message::File(FileAction::Command(command)))
            }
            Self::File(command) => Some(Message::File(FileAction::Command(command))),
            Self::Graph(command) => Some(Message::File(FileAction::Graph(command))),
            Self::Contrast => Some(Message::Contrast),
            Self::JumpToErrors => Some(Message::Build(crate::studio::build::Msg::JumpToErrors)),
            Self::Go(go) => Some(Message::Nav(go.into())),
            Self::Definition => Some(Message::Declare(Act::Definition)),
            Self::Declare(kind) => Some(Message::Declare(Act::Create(kind))),
            Self::Extract(into) => selected.then_some(Message::Declare(Act::Extract(into))),
            Self::Expand => selected.then_some(Message::Declare(Act::Expand)),
            Self::Replace => selected.then_some(Message::Declare(Act::Replace)),
            Self::Export(profile) => (!studio.build.building())
                .then_some(Message::Build(Msg::Export(Event::Ask(profile)))),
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
            Self::SelectLinked(reach) => Some(Message::SelectLinked(reach)),
            Self::Wire(act) => Some(Message::Wire(act)),
            Self::Reroute { hovered } => studio
                .pointed
                .get()
                .filter(|held| held.under || !hovered)
                .filter(|held| {
                    held.tab == studio.workspace.active
                        && held.revision == studio.session().revision()
                })
                .map(|held| {
                    Message::Wire(crate::studio::WireAct::Reroute {
                        tab: held.tab,
                        revision: held.revision,
                        link: held.link,
                        place: crate::studio::Place {
                            position: held.position,
                            // Nothing opens beside a reroute.
                            screen: iced::Point::ORIGIN,
                        },
                    })
                }),
            Self::Find => Some(Message::FocusSearch),
            Self::SearchPalette => Some(Message::FocusPalette),
            Self::AddFrame => Some(Message::AddFrame),
            Self::Formula => Some(Message::File(FileAction::AskFormula)),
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
            Self::Arrange(arrangement) => {
                // Auto Arrange takes the whole graph when nothing is selected.
                (matches!(arrangement, Arrangement::Auto)
                    || studio.selection.len() >= arrangement.minimum())
                .then_some(Message::Arrange(arrangement))
            }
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
            // What is selected on the canvas, else the declaration last picked.
            Self::Delete => (selected || studio.selected_frame.is_some())
                .then_some(Message::Delete)
                .or_else(|| {
                    let id = studio.declarations.picked()?;
                    Some(Message::Declare(Act::Delete(id)))
                }),
            Self::Rename => (studio.selected().is_some()
                || studio.selected_frame.is_some()
                || studio.declarations.picked().is_some())
            .then_some(Message::BeginRename),
            Self::Validate => Some(Message::Validate),
            Self::SyncReference => Some(Message::Reference(crate::studio::reference::Msg::Sync)),
            Self::UpdateMembers => Some(Message::Reference(crate::studio::reference::Msg::Update)),
            Self::Assets(sort) => Some(Message::Assets(Asset::Pick(sort))),
            Self::ImportOptions => Some(Message::ImportOptions(
                crate::studio::import_options::Msg::Open,
            )),
            Self::ResourceTools => Some(Message::ResourceTools(
                crate::studio::resource_tools::Msg::Open,
            )),
            Self::RunTool(tool) => (tool < studio.offered_tools().len()).then_some(
                Message::ResourceTools(crate::studio::resource_tools::Msg::Run { tool, on: None }),
            ),
            Self::Compile => Some(Message::Build(Msg::Compile)),
            Self::Build => Some(Message::Build(Msg::Build)),
            Self::CancelBuild => studio
                .build
                .building()
                .then_some(Message::Build(Msg::Cancel)),
            Self::Run => (!studio.run.running()).then_some(Message::Run(run::Msg::Start)),
            Self::StopRun => studio.run.active().then_some(Message::Run(run::Msg::Stop)),
            // A run that still waits for its build has nothing to stop, and
            // no game is ended while other work keeps it from starting again.
            Self::Rerun => {
                (studio.run.active() && !studio.run.waiting() && !studio.build.building())
                    .then_some(Message::Build(Msg::Rerun))
            }
            Self::PauseRun => studio
                .run
                .running()
                .then_some(Message::Run(run::Msg::Pause)),
            Self::ContinueRun => studio
                .run
                .stopped_now()
                .then_some(Message::Run(run::Msg::Resume)),
            Self::StepOver => studio
                .run
                .stopped_now()
                .then_some(Message::Run(run::Msg::StepOver)),
            Self::StepInto => studio
                .run
                .stopped_now()
                .then_some(Message::Run(run::Msg::StepInto)),
            Self::StepOut => studio
                .run
                .stopped_now()
                .then_some(Message::Run(run::Msg::StepOut)),
            Self::Palette => Some(Message::Right(RightTab::Palette)),
            Self::Explorer => Some(Message::Explorer),
            Self::ResetWorkspace => Some(Message::ResetWorkspace),
            Self::Inspector => Some(Message::Inspector),
            Self::Dock(tab) => Some(Message::Dock(tab)),
            Self::Debugger(view) => Some(Message::Run(run::Msg::View(view))),
            Self::Minimap => Some(Message::Minimap),
            Self::Focus => Some(Message::Focus),
            Self::Camera(action) => Some(Message::Camera(action)),
            Self::Aid(aid) => Some(Message::Aid(aid)),
        }
    }
}
