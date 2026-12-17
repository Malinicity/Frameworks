//! Keyboard traversal of the buttons of a modal decision.

use super::{Action, Choice, Dialog, Files};

/// A dialog button that the keyboard can reach and activate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Control {
    Discard,
    Cancel,
    Confirm,
    SaveCopy,
    Recovery(Choice),
}

impl Control {
    pub fn action(self) -> Action {
        match self {
            Self::Discard => Action::Discard,
            Self::Cancel => Action::Cancel,
            Self::Confirm => Action::Confirm,
            Self::SaveCopy => Action::SaveCopy,
            Self::Recovery(choice) => Action::Recovery(choice),
        }
    }
}

impl Dialog {
    /// Buttons in the order they appear. Forms return none: their text fields
    /// take the ordinary widget focus and submit with Enter.
    fn controls(&self) -> Vec<Control> {
        match self {
            Self::Browse(_) => Vec::new(),
            Self::Confirm { .. } => Vec::from([Control::Cancel, Control::Confirm]),
            Self::Unsaved { .. } => {
                Vec::from([Control::Discard, Control::Cancel, Control::Confirm])
            }
            Self::Conflict { .. } => {
                Vec::from([Control::Confirm, Control::Cancel, Control::SaveCopy])
            }
            Self::Notice { .. } => Vec::from([Control::Cancel]),
            Self::Recovery(recovery) => {
                let mut controls = Vec::new();
                for (index, found) in recovery.found().iter().enumerate() {
                    if let Ok(draft) = &found.draft {
                        controls.push(Control::Recovery(Choice::Recover(index)));
                        if draft.origin.is_some() {
                            controls.push(Control::Recovery(Choice::KeepBoth(index)));
                        }
                    }
                    controls.push(Control::Recovery(Choice::Discard(index)));
                }
                controls.push(Control::Cancel);
                controls
            }
        }
    }
}

impl Files {
    pub(in crate::studio) const fn focused(&self) -> Option<Control> {
        self.focused
    }

    /// Move to the neighbouring button. Returns false when the open dialog has
    /// no buttons of its own to traverse.
    pub(in crate::studio) fn step_focus(&mut self, reverse: bool) -> bool {
        let controls = match &self.dialog {
            Some(dialog) => dialog.controls(),
            None => return false,
        };
        let last = match controls.len().checked_sub(1) {
            Some(last) => last,
            None => return false,
        };
        let current = controls
            .iter()
            .position(|control| Some(*control) == self.focused);
        let next = match (current, reverse) {
            (None, false) => 0,
            (None, true) => last,
            (Some(index), false) if index == last => 0,
            (Some(index), false) => index.saturating_add(1),
            (Some(0), true) => last,
            (Some(index), true) => index.saturating_sub(1),
        };
        self.focused = controls.get(next).copied();
        true
    }
}
