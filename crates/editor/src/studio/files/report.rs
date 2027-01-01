//! Which file messages are reports from work running in the background, as
//! opposed to something the user just did.

use super::{Action, recent, recovery};
use crate::studio::project_settings::Msg;

impl Action {
    /// A result that background work delivers on its own schedule. It is no act
    /// of the user, so it must not close a menu they have opened, and it is not
    /// held back by an activation: a save whose answer is refused stays in
    /// flight. Every action is placed by name, so a new one does not compile
    /// until it is placed.
    pub(in crate::studio) const fn is_report(&self) -> bool {
        match self {
            Self::Hub(message) => message.is_answer(),
            Self::Draft(event) => match event {
                recovery::Event::Due(_)
                | recovery::Event::Written(..)
                | recovery::Event::Removed(..)
                | recovery::Event::Claimed { .. }
                | recovery::Event::Discarded(_)
                | recovery::Event::Returned(_) => true,
                // What its author asked to see is answered to them.
                recovery::Event::Found { asked, .. } => !*asked,
            },
            Self::Recent(
                recent::Event::Loaded(_) | recent::Event::Stored(_) | recent::Event::Checked(..),
            )
            | Self::Listed(..)
            | Self::Loaded(..)
            | Self::Rows(..)
            | Self::Saved(_)
            | Self::SavedSet(_)
            | Self::Startup(_)
            | Self::Settled(..)
            | Self::Pending(_)
            | Self::Journals(_)
            | Self::Verified(_)
            | Self::Reverted(_)
            | Self::Compared(..)
            | Self::Looked(_)
            | Self::MergeRead(_)
            | Self::MergeCheck(_)
            | Self::Checked(..)
            | Self::ProjectSettings(Msg::Read(..) | Msg::Saved(..)) => true,
            Self::ProjectSettings(
                Msg::Name(_)
                | Msg::Scene(_)
                | Msg::Input(_)
                | Msg::Limit(..)
                | Msg::Image(..)
                | Msg::Layers(_),
            )
            | Self::Command(_)
            | Self::Cancel
            | Self::Location(_)
            | Self::Go
            | Self::Choose(_)
            | Self::Name(_)
            | Self::Setting(..)
            | Self::ClearSetting(_)
            | Self::Preference(_)
            | Self::Submit
            | Self::Confirm
            | Self::Default
            | Self::SaveCopy
            | Self::Discard
            | Self::Recovery(_)
            | Self::Graph(_)
            | Self::RecentChoice(_)
            | Self::Diff(_)
            | Self::AskFormula
            | Self::Formula(_)
            | Self::Commands(_)
            | Self::Pick(_)
            | Self::Keys(_)
            | Self::MergeSide(_)
            | Self::MergeShow(_)
            | Self::OfferConnections
            | Self::Connect(_) => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, recent, recovery};
    use crate::graph::{ContextRequest, ContextTarget};
    use crate::storage::StoreError;
    use crate::studio::{Menu, Message, Studio};
    use visual::graph::{GraphError, Position};

    fn reports() -> Vec<Action> {
        vec![
            Action::Draft(recovery::Event::Due(0)),
            Action::Draft(recovery::Event::Written(0, Ok(()))),
            Action::Draft(recovery::Event::Removed(0, Ok(()))),
            Action::Recent(recent::Event::Loaded(Ok(Vec::new()))),
            Action::Recent(recent::Event::Stored(Ok(()))),
            Action::Pending(Ok(false)),
            Action::Journals(Vec::new()),
            Action::Listed(0, Err(StoreError::Interrupted)),
            Action::Loaded(0, Err(StoreError::Interrupted)),
            Action::Rows(0, Err("unread")),
            Action::Compared(0, Err(StoreError::Interrupted)),
            Action::Recent(recent::Event::Checked(0, Vec::new())),
            Action::Draft(recovery::Event::Discarded(Ok(()))),
            Action::Draft(recovery::Event::Returned(Ok(()))),
        ]
    }

    #[test]
    fn background_reports_leave_an_open_menu_open() -> Result<(), GraphError> {
        for report in reports() {
            let mut studio = Studio::new()?;
            drop(studio.update(Message::Menu(Menu::File)));
            drop(studio.update(Message::File(report)));
            assert_eq!(studio.menu, Some(Menu::File));
        }
        Ok(())
    }

    #[test]
    fn background_reports_leave_a_context_menu_open() -> Result<(), GraphError> {
        for report in reports() {
            let mut studio = Studio::new()?;
            let request = ContextRequest {
                tab: studio.workspace.active,
                revision: studio.session().revision(),
                target: ContextTarget::Canvas,
                position: Position::new(0, 0),
                screen: iced::Point::ORIGIN,
            };
            drop(studio.update(Message::OpenContext(request)));
            drop(studio.update(Message::File(report)));
            assert!(studio.context.is_some());
        }
        Ok(())
    }

    #[test]
    fn the_answer_to_a_recovery_scan_is_not_a_background_report() -> Result<(), GraphError> {
        let mut studio = Studio::new()?;
        drop(studio.update(Message::Menu(Menu::File)));
        let found = crate::storage::draft::Scan {
            found: Vec::new(),
            more: 0,
            unreadable: 0,
        };
        drop(
            studio.update(Message::File(Action::Draft(recovery::Event::Found {
                asked: true,
                result: Ok(found),
            }))),
        );
        assert!(studio.menu.is_none());
        Ok(())
    }

    #[test]
    fn a_failed_report_is_still_said() -> Result<(), GraphError> {
        let mut studio = Studio::new()?;
        drop(studio.update(Message::Menu(Menu::File)));
        let failed = recovery::Event::Written(0, Err(StoreError::Interrupted));
        drop(studio.update(Message::File(Action::Draft(failed))));
        assert_eq!(studio.status, StoreError::Interrupted.message());
        assert_eq!(studio.menu, Some(Menu::File));
        Ok(())
    }
}
