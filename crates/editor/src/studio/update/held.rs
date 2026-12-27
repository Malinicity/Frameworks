//! What stays possible while something holds the editor.

use crate::studio::help::Aid;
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
            | Message::Aid(Aid::About | Aid::Manual)
            | Message::Contrast
    )
}

/// What reaches the editor while a window is open over it. A pending decision
/// owns the rest of the interaction.
pub(super) fn passes_a_dialog(message: &Message) -> bool {
    matches!(
        message,
        Message::File(_)
            | Message::FocusStep(_)
            | Message::DockScroll(..)
            // The preferences and the build settings have these buttons.
            | Message::Contrast
            | Message::Build(build::Msg::Profile)
            // Reading the manual changes nothing.
            | Message::Aid(Aid::Manual)
    )
}

#[cfg(test)]
mod tests {
    use super::passes_a_dialog;
    use crate::studio::Message;
    use crate::studio::help::Aid;

    #[test]
    fn the_manual_opens_from_the_window_over_the_editor_and_nothing_else_of_help() {
        assert!(passes_a_dialog(&Message::Aid(Aid::Manual)));
        assert!(!passes_a_dialog(&Message::Aid(Aid::About)));
        assert!(!passes_a_dialog(&Message::Undo));
    }
}
