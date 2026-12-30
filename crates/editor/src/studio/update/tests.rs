use super::{Message, Studio};
use crate::studio::reference::Msg;
use visual::graph::{GraphError, Position};

#[test]
fn opening_the_palette_searches_from_nothing() -> Result<(), GraphError> {
    let mut studio = Studio::new()?;
    drop(studio.update(Message::Reference(Msg::Find(String::from("body")))));
    assert_eq!(studio.search, "body", "a filtered palette keeps its filter");
    drop(studio.update(Message::FocusPalette));
    assert_eq!(studio.search, "");
    studio.search = String::from("body");
    let at = Position::new(40, 30);
    drop(studio.update(Message::AddHere(at)));
    assert_eq!(studio.search, "", "Add Node of the graph menu opens it too");
    assert_eq!(studio.add_position, Some(at));
    Ok(())
}

mod popup {
    use super::*;
    use crate::graph::{ContextRequest, ContextTarget};
    use crate::studio::assets::Sort;
    use crate::studio::{Command, Menu, menu::Submenu};

    #[test]
    fn choosing_a_command_that_opens_a_window_closes_the_menu() -> Result<(), GraphError> {
        let mut studio = Studio::new()?;
        for command in [
            Command::Assets(Sort::Resources),
            Command::ImportOptions,
            Command::ResourceTools,
        ] {
            drop(studio.update(Message::Menu(Menu::Tools)));
            let message = command.message(&studio);
            assert!(message.is_some(), "{command:?}");
            if let Some(message) = message {
                drop(studio.update(message));
            }
            assert!(studio.menu.is_none(), "{command:?}");
            drop(studio.update(Message::DismissPopup));
        }
        Ok(())
    }

    #[test]
    fn popup_dismissal_preserves_document_and_menu_switching() -> Result<(), GraphError> {
        let mut studio = Studio::new()?;
        let revision = studio.session().revision();
        for menu in Menu::ALL {
            drop(studio.update(Message::Menu(menu)));
            assert_eq!(studio.menu, Some(menu));
            drop(studio.update(Message::DismissPopup));
            assert!(studio.menu.is_none());
            assert!(studio.submenu.is_none());
        }
        drop(studio.update(Message::Menu(Menu::Graph)));
        drop(studio.update(Message::Submenu(Submenu::Align)));
        assert_eq!(studio.submenu, Some(Submenu::Align));
        drop(studio.update(Message::Menu(Menu::Edit)));
        assert_eq!(studio.menu, Some(Menu::Edit));
        assert!(studio.submenu.is_none());
        drop(studio.update(Message::Menu(Menu::Edit)));
        assert!(studio.menu.is_none());
        let request = ContextRequest {
            tab: studio.workspace.active,
            revision,
            target: ContextTarget::Canvas,
            position: Position::new(0, 0),
            screen: iced::Point::ORIGIN,
        };
        drop(studio.update(Message::OpenContext(request)));
        assert!(studio.context.is_some());
        drop(studio.update(Message::DismissPopup));
        assert!(studio.context.is_none());
        assert_eq!(studio.session().revision(), revision);
        Ok(())
    }
}

mod feedback {
    use super::*;

    #[test]
    fn rejected_names_keep_model_and_visible_error() -> Result<(), GraphError> {
        let mut studio = Studio::new()?;
        let id = studio.selected().ok_or(GraphError::MissingNode)?;
        let revision = studio.session().revision();
        let original = studio.name.clone();
        for invalid in [String::new(), "W".repeat(81)] {
            drop(studio.update(Message::Name(invalid)));
            drop(studio.update(Message::Rename));
            assert_eq!(studio.name_error, Some(GraphError::InvalidTitle));
            assert_eq!(studio.session().revision(), revision);
            assert_eq!(
                studio
                    .session()
                    .graph()
                    .node(id)
                    .ok_or(GraphError::MissingNode)?
                    .title(),
                original
            );
        }
        drop(studio.update(Message::Name(String::from("Corrected"))));
        drop(studio.update(Message::Rename));
        assert_eq!(studio.name_error, None);
        assert_eq!(
            studio
                .session()
                .graph()
                .node(id)
                .ok_or(GraphError::MissingNode)?
                .title(),
            "Corrected"
        );
        Ok(())
    }

    #[test]
    fn both_title_fields_recover_without_stale_feedback() -> Result<(), GraphError> {
        for frame in [false, true] {
            let mut studio = Studio::new()?;
            if frame {
                drop(studio.update(Message::AddFrame));
            }
            for value in [" ".repeat(4), String::new(), "界".repeat(81)] {
                let revision = studio.session().revision();
                drop(studio.update(Message::Name(value)));
                drop(studio.update(Message::Rename));
                assert_eq!(studio.name_error, Some(GraphError::InvalidTitle));
                assert_eq!(studio.session().revision(), revision);
                drop(studio.update(Message::Name("x".into())));
                assert_eq!(studio.name_error, None);
                assert_ne!(studio.status, GraphError::InvalidTitle.message());
            }
            for valid in [
                "x".to_owned(),
                "W".repeat(80),
                "i".repeat(80),
                "  Árbol 漢字 a\u{301}  ".to_owned(),
            ] {
                let before = studio.name.clone();
                drop(studio.update(Message::Name(valid.clone())));
                drop(studio.update(Message::Rename));
                assert_eq!(studio.name, valid.trim());
                assert_eq!(studio.name_error, None);
                drop(studio.update(Message::Undo));
                if valid != "x" {
                    assert_eq!(studio.name, before);
                }
                drop(studio.update(Message::Redo));
                assert_eq!(studio.name, valid.trim());
            }
        }
        Ok(())
    }
}

mod rename {
    use super::*;

    #[test]
    fn submitting_an_unchanged_title_is_not_a_validation_error() -> Result<(), GraphError> {
        for frame in [false, true] {
            let mut studio = Studio::new()?;
            if frame {
                drop(studio.update(Message::AddFrame));
            }
            let title = studio.name.clone();
            let revision = studio.session().revision();
            for draft in [title.clone(), [" ", title.as_str(), "  "].concat()] {
                drop(studio.update(Message::Name(draft)));
                drop(studio.update(Message::Rename));
                assert_eq!(studio.name_error, None);
                assert_eq!(studio.name, title);
                assert_eq!(studio.session().revision(), revision);
            }
        }
        Ok(())
    }
}

mod dock {
    use super::*;
    use crate::studio::DockTab;

    #[test]
    fn dock_offsets_are_reset_and_late_scrolls_ignored() -> Result<(), GraphError> {
        let mut studio = Studio::new()?;
        let shown = studio.workspace.active;
        let revision = studio.session().revision();
        drop(studio.update(Message::DockScroll(DockTab::Source, shown, 900)));
        assert_eq!(studio.dock_scroll, 900);
        drop(studio.update(Message::Dock(DockTab::References)));
        assert_eq!(studio.dock_scroll, 0);
        drop(studio.update(Message::DockScroll(DockTab::Source, shown, 900)));
        assert_eq!(studio.dock_scroll, 0);
        drop(studio.update(Message::DockScroll(DockTab::References, shown, 300)));
        assert_eq!(studio.dock_scroll, 300);
        assert_eq!(studio.session().revision(), revision);
        studio.workspace.create()?;
        let late = studio.workspace.active;
        drop(studio.update(Message::OpenGraph(shown)));
        assert_eq!(studio.dock_scroll, 0);
        drop(studio.update(Message::DockScroll(DockTab::References, late, 300)));
        assert_eq!(studio.dock_scroll, 0);
        Ok(())
    }
}
