//! Which file messages are reports from work running in the background, as
//! opposed to something the user just did.

use super::{Action, recent, recovery};

impl Action {
    /// A result that background work delivers on its own schedule. It is no act
    /// of the user, so it must not close a menu they have opened, and it is not
    /// held back by an activation.
    pub(in crate::studio) const fn is_report(&self) -> bool {
        if let Self::Hub(message) = self {
            return message.is_answer();
        }
        matches!(
            self,
            Self::Checked(..)
                | Self::Startup(_)
                | Self::Settled(..)
                | Self::Pending(_)
                | Self::Journals(_)
                | Self::Draft(
                    recovery::Event::Due(_)
                        | recovery::Event::Written(..)
                        | recovery::Event::Removed(..)
                )
                | Self::Recent(recent::Event::Loaded(_) | recent::Event::Stored(_))
        )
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
