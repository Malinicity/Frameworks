use super::{DOCK_SCROLL_ID, Message, RightTab, Studio, keys};
use crate::graph::{CameraAction, CameraRequest};
use iced::{Task, widget::operation};
use visual::graph::{Edit, GraphError, Position};

impl Studio {
    fn reset_dock_scroll(&mut self) -> Task<Message> {
        self.dock_scroll = 0;
        operation::scroll_to(
            DOCK_SCROLL_ID,
            iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: 0.0 },
        )
    }

    pub(super) fn update(&mut self, message: Message) -> Task<Message> {
        if !matches!(
            &message,
            Message::DockScroll(..)
                | Message::Menu(_)
                | Message::Submenu(_)
                | Message::Search(_)
                | Message::Name(_)
        ) {
            self.menu = None;
            self.submenu = None;
        }
        if !matches!(message, Message::DockScroll(..)) {
            self.context = None;
        }
        let revision = self.session().revision();
        match message {
            Message::DockScroll(dock, graph, offset) => {
                if self.dock == dock && self.workspace.active == graph {
                    self.dock_scroll = offset;
                }
            }
            Message::Shortcut(command) => {
                if let Some(message) = command.message(self) {
                    return self.update(message);
                }
            }
            Message::FocusCanvas => return operation::focus(crate::graph::CANVAS_ID),
            Message::FocusStep(reverse) => {
                return if reverse {
                    operation::focus_previous()
                } else {
                    operation::focus_next()
                };
            }
            Message::FocusSearch => {
                self.explorer = true;
                return operation::focus(keys::SEARCH_ID);
            }
            Message::FocusPalette => {
                self.inspector = true;
                self.right = RightTab::Palette;
                self.add_position = None;
                return operation::focus(keys::PALETTE_ID);
            }
            Message::BeginRename => {
                if self.selected().is_some() || self.selected_frame.is_some() {
                    self.refresh_selection();
                    self.inspector = true;
                    self.right = RightTab::Inspector;
                    return operation::focus(keys::NAME_ID)
                        .chain(operation::select_all(keys::NAME_ID));
                }
            }
            Message::CycleTab(reverse) => {
                let next = self.workspace.next_open(reverse);
                return self.update(Message::OpenGraph(next));
            }
            Message::Nudge(direction) => self.nudge_selection(direction),
            Message::AddFrame => self.add_frame(),
            Message::FrameContext(tab, expected, id, action) => {
                if self.current(tab, expected) {
                    if self.session().graph().frame(id).is_none() {
                        self.status = GraphError::MissingFrame.message();
                    } else {
                        return self.frame_action(id, action);
                    }
                }
            }
            Message::SelectFrame(tab, expected, id) => {
                if self.current(tab, expected) {
                    self.select_frame(id);
                }
            }
            Message::FrameCommit(tab, expected, id, rect) => {
                if self.current(tab, expected) {
                    self.layout_frame(id, rect);
                }
            }
            Message::OpenContext(request) => {
                if request.tab == self.workspace.active && request.revision == revision {
                    if let crate::graph::ContextTarget::Frame(id) = request.target {
                        // Keep the node selection for explicit membership commands.
                        if self.selection.is_empty() {
                            self.select_frame(id);
                        }
                    } else if let Some(id) = request.target.node()
                        && self.selection.binary_search(&id).is_err()
                    {
                        self.select(Some(id));
                    }
                    self.context = Some(request);
                } else {
                    self.status = GraphError::StaleRevision.message();
                }
            }
            Message::DismissPopup => {}
            Message::Reject(error) => self.status = error.message(),
            Message::Copy => self.copy_selection(false),
            Message::Cut => self.copy_selection(true),
            Message::Paste(position) => self.paste(position),
            Message::AddHere(position) => {
                self.add_position = Some(position);
                self.right = RightTab::Palette;
                self.inspector = true;
            }
            Message::OpenGraph(tab) | Message::CloseGraph(tab) => {
                let old = self.workspace.active;
                if matches!(message, Message::OpenGraph(_)) {
                    self.workspace.open(tab);
                } else {
                    self.workspace.close(tab);
                }
                if old != self.workspace.active {
                    self.select(None);
                    self.status = "Graph opened";
                    self.add_position = None;
                    self.camera.sequence = self.camera.sequence.saturating_add(1);
                    self.camera.action = CameraAction::FrameAll;
                    return self.reset_dock_scroll();
                }
            }
            Message::ToggleGroup(group) => self.collapsed ^= group.bit(),
            Message::InspectSymbol(symbol) => {
                self.select(None);
                self.symbol = Some(symbol);
                self.right = RightTab::Inspector;
                self.inspector = true;
            }
            Message::Snap => self.snap = !self.snap,
            Message::Menu(menu) => {
                self.menu = (self.menu != Some(menu)).then_some(menu);
                self.submenu = None;
            }
            Message::Submenu(menu) => {
                self.submenu = (self.submenu != Some(menu)).then_some(menu);
            }
            Message::Right(tab) => {
                self.add_position = None;
                self.right = tab;
                self.inspector = true;
            }
            Message::Dock(tab) => {
                let changed = self.dock != tab;
                self.dock = tab;
                self.diagnostics = true;
                if changed {
                    return self.reset_dock_scroll();
                }
            }
            Message::Camera(action) => {
                if let Some(sequence) = self.camera.sequence.checked_add(1) {
                    self.camera = CameraRequest { sequence, action };
                } else {
                    self.status = GraphError::Exhausted.message();
                }
            }
            Message::Minimap => self.minimap = !self.minimap,
            Message::Focus => {
                let visible = !self.explorer && !self.inspector;
                self.explorer = visible;
                self.inspector = visible;
                self.diagnostics = visible;
            }
            Message::Select(id) => self.select(id),
            Message::ToggleSelection(tab, expected, id) => {
                if self.current(tab, expected) {
                    self.toggle_selection(id);
                }
            }
            Message::SelectAll => self.select_all(),
            Message::SelectArea(tab, expected, area, additive) => {
                if self.current(tab, expected) {
                    self.select_area(area, additive);
                }
            }
            Message::MoveGroup(tab, expected, anchor, position) => {
                if self.current(tab, expected) {
                    self.move_selection(anchor, position);
                }
            }
            Message::DisconnectSelection => self.disconnect_selection(),
            Message::Arrange(arrangement) => self.arrange_selection(arrangement),
            Message::Commit(tab, revision, edit) => {
                if tab == self.workspace.active {
                    self.commit(revision, edit);
                } else {
                    self.status = GraphError::StaleRevision.message();
                }
            }
            Message::SetTarget(_) | Message::SetEnabled(_) | Message::SetBreakpoint(_) => {
                if let Some(node) = self
                    .selected()
                    .and_then(|id| self.session().graph().node(id))
                {
                    let id = node.id();
                    let mut properties = node.properties();
                    match message {
                        Message::SetTarget(target) => properties.target = target,
                        Message::SetEnabled(enabled) => properties.enabled = enabled,
                        Message::SetBreakpoint(breakpoint) => properties.breakpoint = breakpoint,
                        _ => {}
                    }
                    self.commit(revision, Edit::Properties(id, properties));
                }
            }
            Message::Add(kind) => {
                let offset = i32::try_from(self.session().graph().nodes().count())
                    .map_or(0, |count| count.saturating_mul(12));
                let position = match self.add_position.take() {
                    Some(position) => position,
                    None => Position::new(100, 50 + offset),
                };
                self.commit(revision, Edit::Add(kind, position));
            }
            Message::Delete => self.delete_selection(),
            Message::Duplicate => self.duplicate_selection(),
            Message::Undo | Message::Redo => {
                let result = if matches!(message, Message::Undo) {
                    self.workspace.session_mut().undo(revision)
                } else {
                    self.workspace.session_mut().redo(revision)
                };
                self.refresh_selection();
                self.status = match result {
                    Ok(()) => "History updated · new revision",
                    Err(error) => error.message(),
                };
            }
            Message::Search(value) => self.search = value,
            Message::Name(value) => {
                self.name = value;
                self.clear_name_error();
            }
            Message::Rename => {
                if let Some(id) = self.selected_frame {
                    self.rename_frame(id);
                } else if let Some(id) = self.selected() {
                    self.commit(revision, Edit::Rename(id, self.name.clone()));
                }
            }
            Message::Inspector => self.inspector = !self.inspector,
            Message::Explorer => self.explorer = !self.explorer,
            Message::Diagnostics => self.diagnostics = !self.diagnostics,
            Message::Validate => {
                self.status =
                    "Structural links valid by admission · language compilation unavailable";
            }
            Message::About => {
                self.status = "Frameworks · Rust / Iced 0.14.0 · Godot 4.8 target";
            }
        }
        Task::none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::{ContextRequest, ContextTarget};
    use crate::studio::{Menu, menu::Submenu};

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

#[cfg(test)]
mod feedback_tests {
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

#[cfg(test)]
mod rename_tests {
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

#[cfg(test)]
mod dock_tests {
    use super::*;
    use crate::studio::{DockTab, GraphTab};

    #[test]
    fn dock_offsets_are_reset_and_late_scrolls_ignored() -> Result<(), GraphError> {
        let mut studio = Studio::new()?;
        let revision = studio.session().revision();
        drop(studio.update(Message::DockScroll(DockTab::Source, GraphTab::Event, 900)));
        assert_eq!(studio.dock_scroll, 900);
        drop(studio.update(Message::Dock(DockTab::References)));
        assert_eq!(studio.dock_scroll, 0);
        drop(studio.update(Message::DockScroll(DockTab::Source, GraphTab::Event, 900)));
        assert_eq!(studio.dock_scroll, 0);
        drop(studio.update(Message::DockScroll(
            DockTab::References,
            GraphTab::Event,
            300,
        )));
        assert_eq!(studio.dock_scroll, 300);
        assert_eq!(studio.session().revision(), revision);
        drop(studio.update(Message::OpenGraph(GraphTab::Initialization)));
        assert_eq!(studio.dock_scroll, 0);
        drop(studio.update(Message::DockScroll(
            DockTab::References,
            GraphTab::Event,
            300,
        )));
        assert_eq!(studio.dock_scroll, 0);
        Ok(())
    }
}
