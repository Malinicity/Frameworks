use super::Studio;
use visual::graph::{Edit, GraphError, Position};

impl Studio {
    pub(super) fn copy_selection(&mut self, cut: bool) {
        let Some(id) = self.selected else {
            self.status = GraphError::NoChange.message();
            return;
        };
        let Some(node) = self.session().graph().node(id) else {
            self.status = GraphError::MissingNode.message();
            return;
        };
        let template = node.template();
        if cut {
            let revision = self.session().revision();
            if let Err(error) = self.workspace.session_mut().apply(revision, Edit::Delete(id)) {
                self.status = error.message();
                return;
            }
            self.select(None);
        }
        self.clipboard = Some(template);
        self.status = if cut { "Node cut" } else { "Node copied" };
    }

    pub(super) fn paste(&mut self, position: Option<Position>) {
        let Some(template) = self.clipboard.as_ref() else {
            self.status = "Clipboard is empty";
            return;
        };
        let position = match position {
            Some(position) => position,
            None => Position::new(
                template.position().x().saturating_add(35),
                template.position().y().saturating_add(35),
            ),
        };
        let edit = Edit::Paste(template.clone(), position);
        self.commit(self.session().revision(), edit);
    }
}
