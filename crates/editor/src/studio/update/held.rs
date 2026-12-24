//! What an activation of the library leaves possible.

use crate::studio::reference::Msg::{Cancel, Leave};
use crate::studio::{Message, build};

/// What may be done while a library is being activated or installed: looking
/// and stopping, never changing a document, a preference or what is built.
/// A shortcut or a menu key is judged by the message it becomes.
pub(super) fn leaves_the_build_alone(message: &Message) -> bool {
    matches!(
        message,
        Message::Build(build::Msg::File(_) | build::Msg::Show(_) | build::Msg::ShowFinding(_))
            | Message::Menu(_)
            | Message::Submenu(_)
            | Message::MenuKey(_)
            | Message::Shortcut(_)
            | Message::FocusCanvas
            | Message::Outside(_)
            | Message::DockScroll(..)
            | Message::Dock(_)
            | Message::Right(_)
            | Message::Camera(_)
            | Message::Minimap
            | Message::Inspector
            | Message::Explorer
            | Message::Diagnostics
            | Message::Focus
            | Message::Search(_)
            | Message::Seek(_)
            | Message::Reference(Cancel | Leave)
            | Message::ToggleGroup(_)
            | Message::DismissPopup
            | Message::Copy
            | Message::Aid(crate::studio::help::Aid::About)
            | Message::Contrast
    )
}
