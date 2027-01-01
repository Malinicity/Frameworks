//! Who is behind a message. Every one is placed by name, with no catch-all:
//! a message added later does not compile until it is placed here, so what a
//! timer or a worker reports cannot pass for something its author did.

use crate::studio::files::Action;
use crate::studio::navigate::Nav;
use crate::studio::{Message, assets, build, designer, reference, resize, run};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(in crate::studio) enum Origin {
    /// A timer, a worker or the window reports it. Nobody did anything, so
    /// nothing is applied, dismissed or held back for it.
    Itself,
    /// Its author did it without leaving the field.
    Beside,
    /// Its author went on to something else.
    Elsewhere,
}

pub(in crate::studio) const fn origin(message: &Message) -> Origin {
    match message {
        Message::ReadModules | Message::Assets(assets::Msg::Arrived(..)) => Origin::Itself,
        Message::Resize(message) => resized(message),
        Message::Run(message) => ran(message),
        Message::Build(message) => built(message),
        Message::File(action) => filed(action),
        Message::Reference(message) => referred(message),
        Message::Designer(message) => designed(message),
        Message::Nav(nav) => navigated(nav),
        // Each of these serves its own surface, its answers included, and none
        // of it takes the author from a field.
        Message::Access(_)
        | Message::Assets(_)
        | Message::Authoring(_)
        | Message::ResourceTools(_)
        | Message::ImportOptions(_)
        | Message::ImportFile(_)
        | Message::DismissPopup
        | Message::DockScroll(..) => Origin::Beside,
        Message::Menu(_)
        | Message::MenuKey(_)
        | Message::Shortcut(_)
        | Message::FocusCanvas
        | Message::Outside(_)
        | Message::FocusStep(_)
        | Message::FocusSearch
        | Message::FocusPalette
        | Message::BeginRename
        | Message::CycleTab(_)
        | Message::CycleGraph(_)
        | Message::CycleNode(..)
        | Message::Nudge(_)
        | Message::AddFrame
        | Message::FrameContext(..)
        | Message::SelectFrame(..)
        | Message::FrameCommit(..)
        | Message::Copy
        | Message::Cut
        | Message::Paste(_)
        | Message::AddHere(_)
        | Message::Reject(_)
        | Message::OpenContext(_)
        | Message::Escape
        | Message::OpenGraph(_)
        | Message::GraphMenu(_)
        | Message::CloseGraph(_)
        | Message::ToggleGroup(_)
        | Message::Declare(_)
        | Message::Content(_)
        | Message::SetEnabled(_)
        | Message::SetBreakpoint(_)
        | Message::SetDevelopment(_)
        | Message::Snap
        | Message::Submenu(_)
        | Message::Right(_)
        | Message::Dock(_)
        | Message::Camera(_)
        | Message::Minimap
        | Message::Focus
        | Message::Select(_)
        | Message::SelectNode(..)
        | Message::SelectAll
        | Message::SelectLinked(_)
        | Message::SelectArea(..)
        | Message::MoveGroup(..)
        | Message::DisconnectSelection
        | Message::Arrange(_)
        | Message::Commit(..)
        | Message::Create(..)
        | Message::Wire(_)
        | Message::Given(_)
        | Message::Add(_)
        | Message::Delete
        | Message::Duplicate
        | Message::Undo
        | Message::Redo
        | Message::Search(_)
        | Message::AddFirst
        | Message::Seek(_)
        | Message::Name(_)
        | Message::Rename
        | Message::Inspector
        | Message::Explorer
        | Message::ResetWorkspace
        | Message::Diagnostics
        | Message::Validate
        | Message::Aid(_)
        | Message::Contrast => Origin::Elsewhere,
    }
}

const fn resized(message: &resize::Msg) -> Origin {
    match message {
        resize::Msg::Window(_) => Origin::Itself,
        // The separator is already in hand.
        resize::Msg::Drag(_) | resize::Msg::Release => Origin::Beside,
        resize::Msg::Press(_) => Origin::Elsewhere,
    }
}

const fn ran(message: &run::Msg) -> Origin {
    use run::Msg;
    match message {
        Msg::Event(..)
        | Msg::Printed(..)
        | Msg::Passed(..)
        | Msg::Traced(_)
        | Msg::Kept(_)
        | Msg::Unclosed(_) => Origin::Itself,
        Msg::Start
        | Msg::Preview(_)
        | Msg::Stop
        | Msg::StopGame
        | Msg::Game(_)
        | Msg::AddGame
        | Msg::RemoveGame(_)
        | Msg::Arguments(..)
        | Msg::Pause
        | Msg::Resume
        | Msg::StepOver
        | Msg::StepInto
        | Msg::StepOut
        | Msg::Instance(_)
        | Msg::InstanceOf(..)
        | Msg::InstanceFilter(_)
        | Msg::Level(_)
        | Msg::Watch(..)
        | Msg::Fade(_)
        | Msg::View(_)
        | Msg::Follow(_)
        | Msg::Scope(_)
        | Msg::Inspect(_)
        | Msg::Export
        | Msg::Points(_) => Origin::Elsewhere,
    }
}

const fn built(message: &build::Msg) -> Origin {
    use build::{Event, Msg};
    match message {
        Msg::Done(..) | Msg::Committed(..) | Msg::Installed(..) | Msg::Export(Event::Done(_)) => {
            Origin::Itself
        }
        // `Goto` is also how a stop of the game shows its node: the view leaves
        // what the field was about, so it is applied first.
        Msg::Compile
        | Msg::Build
        | Msg::Cancel
        | Msg::Profile
        | Msg::Rerun
        | Msg::File(_)
        | Msg::Show(_)
        | Msg::ShowFinding(_)
        | Msg::Goto(_)
        | Msg::JumpToErrors
        | Msg::Migrate(_)
        | Msg::Export(Event::Ask(_) | Event::Preset(_) | Event::Output(_) | Event::Start) => {
            Origin::Elsewhere
        }
    }
}

const fn filed(action: &Action) -> Origin {
    match action {
        // Going to the hub or elsewhere is leaving the field; what answers is not.
        Action::Hub(message) => {
            if message.is_answer() {
                Origin::Itself
            } else {
                Origin::Elsewhere
            }
        }
        Action::Command(_) | Action::Graph(_) | Action::OfferConnections => Origin::Elsewhere,
        // The answers of the disk come this way too, and the buttons of what
        // asks its author something.
        other => {
            if other.is_report() {
                Origin::Itself
            } else {
                Origin::Beside
            }
        }
    }
}

const fn referred(message: &reference::Msg) -> Origin {
    use reference::Msg;
    match message {
        Msg::Taken(..) => Origin::Itself,
        Msg::Sync
        | Msg::Prepare
        | Msg::Update
        | Msg::Cancel
        | Msg::Favorite(_)
        | Msg::Pick(_)
        | Msg::Find(_)
        | Msg::Seek(_)
        | Msg::Leave => Origin::Elsewhere,
    }
}

const fn designed(message: &designer::Msg) -> Origin {
    use designer::Msg;
    match message {
        Msg::Laid(..) => Origin::Itself,
        Msg::Sizes
        | Msg::Size(_)
        | Msg::Type(..)
        | Msg::Apply
        | Msg::Show
        | Msg::Cancel
        | Msg::Carry(_)
        | Msg::Uncarry => Origin::Elsewhere,
    }
}

const fn navigated(nav: &Nav) -> Origin {
    match nav {
        Nav::Read(..) => Origin::Itself,
        Nav::Back
        | Nav::Forward
        | Nav::FindAll
        | Nav::Query(_)
        | Nav::Reveal(_)
        | Nav::Uses(_)
        | Nav::Depends
        | Nav::Rules
        | Nav::Rename
        | Nav::Marks
        | Nav::Mark(_)
        | Nav::Isolate
        | Nav::Step(_)
        | Nav::Enter => Origin::Elsewhere,
    }
}
