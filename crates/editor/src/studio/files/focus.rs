//! Keyboard traversal of the buttons of a modal decision.

use super::{Action, Choice, Dialog, DiffMsg, Files, RecentChoice};

/// A dialog button that the keyboard can reach and activate.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Control {
    Discard,
    Cancel,
    Confirm,
    SaveCopy,
    Recovery(Choice),
    Recent(RecentChoice),
    Connect(usize),
    Diff(super::diff::Msg),
    MergeSide(usize),
    MergeShow(usize),
}

impl Control {
    pub fn action(self) -> Action {
        match self {
            Self::Discard => Action::Discard,
            Self::Cancel => Action::Cancel,
            Self::Confirm => Action::Confirm,
            Self::SaveCopy => Action::SaveCopy,
            Self::Recovery(choice) => Action::Recovery(choice),
            Self::Recent(choice) => Action::RecentChoice(choice),
            Self::Connect(index) => Action::Connect(index),
            Self::Diff(message) => Action::Diff(message),
            Self::MergeSide(index) => Action::MergeSide(index),
            Self::MergeShow(index) => Action::MergeShow(index),
        }
    }
}

impl Dialog {
    /// Buttons in the order the keyboard reaches them: those of the rows, then
    /// the left of the bar, then its answers. A decision between doing something
    /// and nothing starts on nothing, wherever the two are drawn. Forms return
    /// none: their text fields take the ordinary widget focus and submit with
    /// Enter.
    fn controls(&self) -> Vec<Control> {
        match self {
            Self::Browse(_)
            | Self::GraphName(_)
            | Self::Settings(_)
            | Self::Project(_)
            | Self::Commands(_)
            | Self::Shortcuts(_)
            | Self::Formula { .. }
            | Self::Export(_)
            | Self::Assets(_)
            | Self::ResourceTools(_)
            | Self::ImportOptions(_)
            | Self::ImportFile(_) => Vec::new(),
            Self::Confirm { .. }
            | Self::Startup(_)
            | Self::DeleteGraph { .. }
            | Self::Replace(_)
            | Self::Upgrade { .. }
            | Self::Report(_)
            | Self::Impact { .. }
            | Self::Revert(_) => Vec::from([Control::Cancel, Control::Confirm]),
            Self::Rows(sheet) if sheet.plan.is_none() => Vec::from([Control::Cancel]),
            Self::Rows(_) => Vec::from([Control::Cancel, Control::Confirm]),
            Self::Unsaved { .. } | Self::Unproven { .. } => {
                Vec::from([Control::Discard, Control::Confirm, Control::Cancel])
            }
            // What could not be read cannot be migrated over.
            Self::Migrate(made) if made.blocked() => Vec::from([Control::Cancel]),
            Self::Migrate(_) | Self::Spread(_) => Vec::from([Control::Cancel, Control::Confirm]),
            Self::Conflict { .. } | Self::Unverified { .. } => {
                Vec::from([Control::Confirm, Control::SaveCopy, Control::Cancel])
            }
            Self::Notice { .. } | Self::BuildSettings | Self::About => Vec::from([Control::Cancel]),
            Self::Diff(diff) => {
                let step = [DiffMsg::Previous, DiffMsg::Next];
                let mut controls: Vec<_> = step.map(Control::Diff).into();
                if diff.there().is_some() {
                    controls.push(Control::Diff(DiffMsg::Go));
                }
                controls.push(Control::Cancel);
                controls
            }
            Self::Merge(review) => {
                let mut controls = Vec::new();
                for index in 0..review.clashes.len() {
                    if review.place(index).is_some() {
                        controls.push(Control::MergeShow(index));
                    }
                    controls.push(Control::MergeSide(index));
                }
                let first = review.clashes.len();
                for index in first..first + review.incoming.len() {
                    if review.place(index).is_some() {
                        controls.push(Control::MergeShow(index));
                    }
                }
                controls.extend([Control::Cancel, Control::Confirm]);
                controls
            }
            Self::Recent(list) => {
                let mut controls = Vec::new();
                for (index, item) in list.items().iter().enumerate() {
                    if item.available {
                        controls.push(Control::Recent(RecentChoice::Open(index)));
                    }
                    controls.push(Control::Recent(RecentChoice::Remove(index)));
                }
                if !list.items().is_empty() {
                    controls.push(Control::Recent(RecentChoice::Clear));
                }
                controls.push(Control::Cancel);
                controls
            }
            Self::Connect(list) => {
                let mut controls = Vec::new();
                for index in 0..list.offers().len() {
                    controls.push(Control::Connect(index));
                }
                controls.push(Control::Cancel);
                controls
            }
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
