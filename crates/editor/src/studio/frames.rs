use super::Studio;
use crate::graph::new_frame_rect;
use visual::graph::{FrameId, FrameRect, GraphError};

impl Studio {
    pub(super) fn add_frame(&mut self) {
        let position = self.add_position.take();
        let revision = self.session().revision();
        let result = new_frame_rect(self.session().graph(), &self.selection, position)
            .and_then(|rect| self.workspace.session_mut().add_frame(
                revision, "New comment", rect, &self.selection,
            ));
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
        self.status = match self.workspace.session_mut().layout_frame(revision, id, rect) {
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
        let result = self.workspace.session_mut().rename_frame(revision, id, &self.name);
        self.status = match result {
            Ok(()) => "Comment frame renamed",
            Err(error) => error.message(),
        };
        if result != Err(GraphError::InvalidTitle) {
            self.refresh_selection();
        }
    }
}
