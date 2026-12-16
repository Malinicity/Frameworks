use super::{FrameAction, Message, Studio};
use crate::graph::new_frame_rect;
use visual::graph::{FrameId, FrameRect, GraphError, MembershipEdit, Node};

impl Studio {
    pub(super) fn frame_action_available(&self, id: FrameId, action: FrameAction) -> bool {
        let graph = self.session().graph();
        let Some(frame) = graph.frame(id) else {
            return false;
        };
        match action {
            FrameAction::Contents => graph.frame_members(id).next().is_some(),
            FrameAction::Membership(edit) => self
                .selection
                .iter()
                .any(|node| frame.has_member(*node) == (edit == MembershipEdit::Detach)),
            _ => true,
        }
    }

    pub(super) fn frame_action(&mut self, id: FrameId, action: FrameAction) -> iced::Task<Message> {
        match action {
            FrameAction::Rename => {
                self.select_frame(id);
                return self.update(Message::BeginRename);
            }
            FrameAction::Focus => {
                self.select_frame(id);
                return self.update(Message::Camera(crate::graph::CameraAction::FrameSelection));
            }
            FrameAction::Delete => self.delete_frame(id),
            FrameAction::Contents => {
                self.selected_frame = None;
                self.selection.clear();
                self.selection.extend(
                    self.workspace
                        .session()
                        .graph()
                        .frame_members(id)
                        .map(Node::id),
                );
                self.refresh_selection();
                self.status = "Frame contents selected";
            }
            FrameAction::Membership(edit) => {
                let revision = self.session().revision();
                self.status = match self.workspace.session_mut().edit_frame_members(
                    revision,
                    id,
                    edit,
                    &self.selection,
                ) {
                    Ok(()) => "Comment frame membership updated",
                    Err(error) => error.message(),
                };
            }
        }
        iced::Task::none()
    }

    pub(super) fn add_frame(&mut self) {
        let position = self.add_position.take();
        let revision = self.session().revision();
        let result =
            new_frame_rect(self.session().graph(), &self.selection, position).and_then(|rect| {
                self.workspace.session_mut().add_frame(
                    revision,
                    "New comment",
                    rect,
                    &self.selection,
                )
            });
        match result {
            Ok(id) => {
                self.select_frame(id);
                self.right = super::RightTab::Inspector;
                self.inspector = true;
                self.status = "Comment frame added";
            }
            Err(error) => self.status = error.message(),
        }
    }

    pub(super) fn layout_frame(&mut self, id: FrameId, rect: FrameRect) {
        let revision = self.session().revision();
        self.status = match self
            .workspace
            .session_mut()
            .layout_frame(revision, id, rect)
        {
            Ok(()) => "Comment frame updated",
            Err(error) => error.message(),
        };
    }

    pub(super) fn delete_frame(&mut self, id: FrameId) {
        let revision = self.session().revision();
        match self.workspace.session_mut().delete_frame(revision, id) {
            Ok(()) => {
                self.select(None);
                self.status = "Comment frame deleted";
            }
            Err(error) => self.status = error.message(),
        }
    }

    pub(super) fn rename_frame(&mut self, id: FrameId) {
        let revision = self.session().revision();
        let result = self
            .workspace
            .session_mut()
            .rename_frame(revision, id, &self.name);
        self.status = match result {
            Ok(()) => "Comment frame renamed",
            Err(error) => error.message(),
        };
        match result {
            Ok(()) => self.refresh_selection(),
            Err(error) => self.name_error = Some(error),
        }
    }
}
