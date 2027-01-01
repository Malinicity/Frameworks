//! Every command that can have a key: the name it is kept by and its default
//! chords. A command of a menu takes its label from the menu; one that stands
//! in no menu says its own.

use super::{Chord, Slots};
use crate::graph::{Arrangement, CameraAction, Direction};
use crate::studio::assets::Sort;
use crate::studio::declare::NewSymbol;
use crate::studio::files::{FileCommand as F, GraphCommand as GC};
use crate::studio::help::Aid;
use crate::studio::menu::Command as C;
use crate::studio::navigate::Go;
use crate::studio::run::DebugView;
use crate::studio::{DockTab, Reach};
use builder::Profile;
use iced::keyboard::key::Named;
use visual::authoring::Extraction;

pub(in crate::studio) struct Row {
    pub name: &'static str,
    pub title: Option<&'static str>,
    pub command: C,
    pub keys: Slots,
}

const fn row(name: &'static str, command: C, keys: Slots) -> Row {
    Row {
        name,
        title: None,
        command,
        keys,
    }
}

const fn free(name: &'static str, command: C) -> Row {
    row(name, command, [None, None])
}

const fn one(name: &'static str, command: C, chord: Chord) -> Row {
    row(name, command, [Some(chord), None])
}

const fn two(name: &'static str, command: C, first: Chord, other: Chord) -> Row {
    row(name, command, [Some(first), Some(other)])
}

const fn called(mut row: Row, title: &'static str) -> Row {
    row.title = Some(title);
    row
}

const fn key(character: char) -> Chord {
    Chord::letter(character)
}

const fn ctrl(character: char) -> Chord {
    Chord::letter(character).ctrl()
}

const fn ctrl_shift(character: char) -> Chord {
    Chord::letter(character).ctrl().shift()
}

const fn named(key: Named) -> Chord {
    Chord::named(key)
}

const fn cycle(reverse: bool, extend: bool) -> C {
    C::CycleNode { reverse, extend }
}

const fn nudge(name: &'static str, way: Direction, arrow: Named, title: &'static str) -> Row {
    let nudged = two(name, C::Nudge(way), named(arrow), named(arrow).shift());
    called(nudged, title)
}

pub(in crate::studio) const ROWS: &[Row] = &[
    free("File.NewProject", C::File(F::NewProject)),
    one("File.NewDocument", C::File(F::New), ctrl('n')),
    free("File.NewSample", C::File(F::NewSample)),
    free("File.OpenProject", C::File(F::OpenProject)),
    free("File.OpenFolder", C::File(F::OpenFolder)),
    free("File.ImportProject", C::File(F::ImportProject)),
    free("File.ImportFile", C::File(F::ImportFile)),
    one("File.OpenDocument", C::File(F::Open), ctrl('o')),
    free("File.OpenRecent", C::File(F::Recent)),
    free("File.RecoverWork", C::File(F::Recover)),
    free("File.RecoverSaves", C::File(F::RecoverSaves)),
    one("File.Save", C::File(F::Save), ctrl('s')),
    one("File.SaveAll", C::File(F::SaveAll), ctrl_shift('s')),
    one("File.SaveAs", C::File(F::SaveAs), ctrl('s').alt()),
    free("File.StartupDocument", C::File(F::StartupDocument)),
    free("File.ProjectSettings", C::File(F::ProjectSettings)),
    free("File.Revert", C::File(F::Revert)),
    free("File.Merge", C::File(F::Merge)),
    free("File.Compare", C::File(F::Compare)),
    free("File.CompareWith", C::File(F::CompareWith)),
    one("File.Preferences", C::File(F::Preferences), ctrl(',')),
    one("File.CloseTab", C::CloseTab, ctrl('w')),
    free("File.CloseDocument", C::File(F::Close)),
    free("File.CloseProject", C::File(F::CloseProject)),
    free("File.Exit", C::File(F::Exit)),
    free("File.ExportDebug", C::Export(Profile::Debug)),
    free("File.ExportRelease", C::Export(Profile::Release)),
    free("File.ExportSource", C::File(F::ExportSource)),
    free("File.ExportDocument", C::File(F::ExportDocument)),
    one("Edit.Undo", C::Undo, ctrl('z')),
    two("Edit.Redo", C::Redo, ctrl_shift('z'), ctrl('y')),
    one("Edit.Cut", C::Cut, ctrl('x')),
    one("Edit.Copy", C::Copy, ctrl('c')),
    one("Edit.Paste", C::Paste(None), ctrl('v')),
    one("Edit.Duplicate", C::Duplicate, ctrl('d')),
    one("Edit.Delete", C::Delete, named(Named::Delete)),
    two("Edit.Find", C::Find, ctrl('f'), ctrl('k')),
    free("Edit.CommandPalette", C::Aid(Aid::Commands)),
    free("Edit.KeyboardShortcuts", C::Aid(Aid::Shortcuts)),
    one("Edit.SelectAll", C::SelectAll, ctrl('a')),
    free("Edit.SelectInvert", C::SelectLinked(Reach::Invert)),
    free("Edit.SelectUpstream", C::SelectLinked(Reach::Upstream)),
    free("Edit.SelectDownstream", C::SelectLinked(Reach::Downstream)),
    one("Graph.New", C::Graph(GC::New), ctrl_shift('n')),
    one("Graph.Rename", C::Graph(GC::Rename(None)), ctrl_shift('r')),
    one(
        "Graph.Duplicate",
        C::Graph(GC::Duplicate(None)),
        ctrl_shift('d'),
    ),
    one(
        "Graph.Delete",
        C::Graph(GC::Delete(None)),
        named(Named::Delete).ctrl().shift(),
    ),
    two(
        "Graph.AddNode",
        C::SearchPalette,
        named(Named::Space),
        ctrl_shift('p'),
    ),
    one(
        "Graph.AddConstant",
        C::Declare(NewSymbol::Member),
        ctrl_shift('e'),
    ),
    one(
        "Graph.AddFunction",
        C::Declare(NewSymbol::Function),
        ctrl_shift('u'),
    ),
    free("Graph.AddMacro", C::Declare(NewSymbol::Macro)),
    free("Graph.AddSignal", C::Declare(NewSymbol::Signal(None))),
    free("Graph.AddFormula", C::Formula),
    one("Graph.AddFrame", C::AddFrame, key('c')),
    free("Graph.SaveTemplate", C::File(F::SaveTemplate)),
    free("Graph.InsertTemplate", C::File(F::InsertTemplate)),
    one(
        "Graph.InsertReroute",
        C::Reroute { hovered: true },
        key('r'),
    ),
    free("Graph.ExtractFunction", C::Extract(Extraction::Function)),
    free("Graph.ExtractMacro", C::Extract(Extraction::Macro)),
    free("Graph.Expand", C::Expand),
    free("Graph.AlignLeft", C::Arrange(Arrangement::Left)),
    free("Graph.AlignCenter", C::Arrange(Arrangement::Center)),
    free("Graph.AlignRight", C::Arrange(Arrangement::Right)),
    free("Graph.AlignTop", C::Arrange(Arrangement::Top)),
    free("Graph.AlignMiddle", C::Arrange(Arrangement::Middle)),
    free("Graph.AlignBottom", C::Arrange(Arrangement::Bottom)),
    free(
        "Graph.DistributeHorizontally",
        C::Arrange(Arrangement::Horizontal),
    ),
    free(
        "Graph.DistributeVertically",
        C::Arrange(Arrangement::Vertical),
    ),
    one(
        "Graph.Straighten",
        C::Arrange(Arrangement::Straighten),
        key('q'),
    ),
    free("Graph.AutoArrange", C::Arrange(Arrangement::Auto)),
    one(
        "Graph.FrameSelection",
        C::Camera(CameraAction::FrameSelection),
        key('f'),
    ),
    one(
        "Graph.FrameAll",
        C::Camera(CameraAction::FrameAll),
        named(Named::Home),
    ),
    one("Graph.ConnectPins", C::ConnectPins, ctrl('l')),
    one(
        "Graph.NextNode",
        cycle(false, false),
        named(Named::PageDown),
    ),
    one(
        "Graph.AddNextNode",
        cycle(false, true),
        named(Named::PageDown).shift(),
    ),
    free("Graph.DisconnectSelection", C::DisconnectSelected),
    // Only the menu of a node offers it.
    called(
        free("Graph.ToggleEnabled", C::ToggleEnabled),
        "Node · Toggle Enabled",
    ),
    one("Graph.Validate", C::Validate, named(Named::F7)),
    one("Refactor.Rename", C::Rename, named(Named::F2)),
    one(
        "Refactor.FindReferences",
        C::Dock(DockTab::References),
        named(Named::F12).shift(),
    ),
    one("Refactor.Definition", C::Definition, named(Named::F12)),
    one(
        "Refactor.Back",
        C::Go(Go::Back),
        named(Named::ArrowLeft).alt(),
    ),
    one(
        "Refactor.Forward",
        C::Go(Go::Forward),
        named(Named::ArrowRight).alt(),
    ),
    one("Refactor.FindAll", C::Go(Go::FindAll), ctrl_shift('f')),
    free("Refactor.ReplaceNode", C::Replace),
    one("Build.Compile", C::Compile, ctrl('b')),
    free("Build.Build", C::Build),
    free("Build.Cancel", C::CancelBuild),
    free("Build.WriteContent", C::File(F::WriteContent)),
    free("Build.ShowSource", C::Dock(DockTab::Source)),
    free("Build.JumpToErrors", C::JumpToErrors),
    free("Build.Settings", C::Aid(Aid::BuildSettings)),
    one("Debug.Run", C::Run, named(Named::F5)),
    one("Debug.Stop", C::StopRun, named(Named::F5).shift()),
    free("Debug.Rerun", C::Rerun),
    one("Debug.Pause", C::PauseRun, named(Named::F6)),
    free("Debug.Continue", C::ContinueRun),
    one("Debug.StepInto", C::StepInto, named(Named::F11)),
    one("Debug.StepOver", C::StepOver, named(Named::F8)),
    one("Debug.StepOut", C::StepOut, named(Named::F11).shift()),
    one(
        "Debug.ToggleBreakpoint",
        C::ToggleBreakpoint,
        named(Named::F9),
    ),
    free("Debug.ClearBreakpoints", C::Aid(Aid::ClearBreakpoints)),
    free(
        "Debug.EnableBreakpoints",
        C::Aid(Aid::SwitchBreakpoints(true)),
    ),
    free(
        "Debug.DisableBreakpoints",
        C::Aid(Aid::SwitchBreakpoints(false)),
    ),
    free("Debug.Breakpoints", C::Debugger(DebugView::Breakpoints)),
    free("Debug.Watches", C::Debugger(DebugView::Execution)),
    free("Debug.AsyncTrace", C::Debugger(DebugView::Trace)),
    free("Debug.Profiler", C::Debugger(DebugView::Profiler)),
    free("View.Explorer", C::Explorer),
    free("View.Inspector", C::Inspector),
    free("View.Diagnostics", C::Dock(DockTab::Diagnostics)),
    free("View.Debugger", C::Dock(DockTab::Debugger)),
    free("View.Output", C::Dock(DockTab::Output)),
    free("View.Timeline", C::Dock(DockTab::Timeline)),
    free("View.Dialogue", C::Dock(DockTab::Dialogue)),
    free("View.StateTree", C::Dock(DockTab::StateTree)),
    free("View.SpatialQuery", C::Dock(DockTab::Query)),
    free("View.Widget", C::Dock(DockTab::Widget)),
    free("View.StateMachine", C::Dock(DockTab::Animation)),
    free("View.SceneComposition", C::Dock(DockTab::Scene)),
    free("View.DataTable", C::Dock(DockTab::Table)),
    free("View.Bookmarks", C::Go(Go::Marks)),
    free("View.AddBookmark", C::Go(Go::Mark(None))),
    free("View.Minimap", C::Minimap),
    free("View.RelatedOnly", C::Go(Go::Isolate)),
    free("View.FocusMode", C::Focus),
    two(
        "View.ZoomIn",
        C::Camera(CameraAction::ZoomIn),
        ctrl('='),
        ctrl('+'),
    ),
    one("View.ZoomOut", C::Camera(CameraAction::ZoomOut), ctrl('-')),
    one("View.ZoomReset", C::Camera(CameraAction::Reset), ctrl('0')),
    free("View.Snap", C::Snap),
    free("View.ResetWorkspace", C::ResetWorkspace),
    free("View.HighContrast", C::Contrast),
    free("Tools.Scenes", C::Assets(Sort::Scenes)),
    free("Tools.Resources", C::Assets(Sort::Resources)),
    free("Tools.ResourceTools", C::ResourceTools),
    free("Tools.ImportOptions", C::ImportOptions),
    free("Tools.SyncCatalog", C::SyncReference),
    free("Tools.UpdateMembers", C::UpdateMembers),
    free("Tools.Dependencies", C::Go(Go::Depends)),
    free("Tools.Rules", C::Go(Go::Rules)),
    one("Help.Documentation", C::Aid(Aid::Manual), named(Named::F1)),
    free("Help.Node", C::Aid(Aid::Node)),
    free("Help.ReportIssue", C::File(F::ReportIssue)),
    free("Help.About", C::Aid(Aid::About)),
    free("Help.Environment", C::Aid(Aid::Environment)),
    called(
        one("Window.MenuBar", C::MenuBar, ctrl('m')),
        "Window · Menu Bar",
    ),
    called(
        one(
            "Window.NextTab",
            C::CycleTab(false),
            named(Named::Tab).ctrl(),
        ),
        "Window · Next Tab",
    ),
    called(
        one(
            "Window.PreviousTab",
            C::CycleTab(true),
            named(Named::Tab).ctrl().shift(),
        ),
        "Window · Previous Tab",
    ),
    called(
        free("Window.NodePalette", C::Palette),
        "Window · Node Palette",
    ),
    called(
        one(
            "Graph.NextGraph",
            C::CycleGraph(false),
            named(Named::PageDown).ctrl(),
        ),
        "Graph · Next Graph",
    ),
    called(
        one(
            "Graph.PreviousGraph",
            C::CycleGraph(true),
            named(Named::PageUp).ctrl(),
        ),
        "Graph · Previous Graph",
    ),
    called(
        one(
            "Graph.PreviousNode",
            cycle(true, false),
            named(Named::PageUp),
        ),
        "Graph · Select Previous Node",
    ),
    called(
        one(
            "Graph.AddPreviousNode",
            cycle(true, true),
            named(Named::PageUp).shift(),
        ),
        "Graph · Add Previous Node to Selection",
    ),
    nudge(
        "Graph.NudgeLeft",
        Direction::Left,
        Named::ArrowLeft,
        "Graph · Nudge Left",
    ),
    nudge(
        "Graph.NudgeRight",
        Direction::Right,
        Named::ArrowRight,
        "Graph · Nudge Right",
    ),
    nudge(
        "Graph.NudgeUp",
        Direction::Up,
        Named::ArrowUp,
        "Graph · Nudge Up",
    ),
    nudge(
        "Graph.NudgeDown",
        Direction::Down,
        Named::ArrowDown,
        "Graph · Nudge Down",
    ),
];
