use super::Studio;
use crate::graph::{Arrangement, Direction, arrange};
use visual::authoring::StructureError;
use visual::graph::{Edit, Fragment, GraphError, NodeId, Position};

pub(super) const PASTE_STEP: i32 = 35;

impl Studio {
    pub(super) fn copy_selection(&mut self, cut: bool) {
        let copied = match self.workspace.copy(&self.selection) {
            Ok(copied) => copied,
            Err(error) => {
                self.status = error.message();
                return;
            }
        };
        // What is deleted is already safe where it is pasted from.
        self.clipboard = Some(copied);
        self.paste_offset = PASTE_STEP;
        if cut {
            let revision = self.session().revision();
            if let Err(error) = self
                .workspace
                .edit()
                .and_then(|editing| editing.delete_nodes(revision, &self.selection))
            {
                self.status = error.message();
                return;
            }
            self.select(None);
        }
        self.status = if cut {
            "Selection cut"
        } else {
            "Selection copied"
        };
    }

    fn offset(fragment: &Fragment, offset: i32) -> Result<Position, GraphError> {
        Ok(Position::new(
            fragment
                .origin()
                .x()
                .checked_add(offset)
                .ok_or(GraphError::Exhausted)?,
            fragment
                .origin()
                .y()
                .checked_add(offset)
                .ok_or(GraphError::Exhausted)?,
        ))
    }

    fn finish_paste(&mut self, result: Result<Vec<NodeId>, StructureError>) {
        match result {
            Ok(ids) => {
                self.selected_frame = None;
                self.selection.clear();
                self.selection.extend(ids);
                self.refresh_selection();
                self.status = "Selection pasted";
            }
            Err(error) => self.status = error.message(),
        }
    }

    pub(super) fn paste(&mut self, position: Option<Position>) {
        let Some(copied) = self.clipboard.as_ref() else {
            self.status = "Clipboard is empty";
            return;
        };
        let cascade = position.is_none();
        let beside = || Self::offset(copied.fragment(), self.paste_offset);
        let position = match position.map_or_else(beside, Ok) {
            Ok(position) => position,
            Err(error) => {
                self.status = error.message();
                return;
            }
        };
        let result = self.workspace.paste(copied, position);
        if cascade && result.is_ok() {
            self.paste_offset = self.paste_offset.saturating_add(PASTE_STEP);
        }
        self.finish_paste(result);
    }

    pub(super) fn duplicate_selection(&mut self) {
        let copied = self.workspace.copy(&self.selection);
        let placed = copied.and_then(|copied| {
            let position = Self::offset(copied.fragment(), PASTE_STEP)?;
            Ok((copied, position))
        });
        let result = placed
            .map_err(StructureError::from)
            .and_then(|(copied, position)| self.workspace.paste(&copied, position));
        self.finish_paste(result);
    }

    pub(super) fn delete_selection(&mut self) {
        if let Some(id) = self.selected_frame {
            self.delete_frame(id);
            return;
        }
        let revision = self.session().revision();
        match self
            .workspace
            .edit()
            .and_then(|editing| editing.delete_nodes(revision, &self.selection))
        {
            Ok(()) => {
                self.select(None);
                self.status = "Selection deleted";
            }
            Err(error) => self.status = error.message(),
        }
    }

    pub(super) fn disconnect_selection(&mut self) {
        let revision = self.session().revision();
        self.status = match self
            .workspace
            .edit()
            .and_then(|editing| editing.disconnect_nodes(revision, &self.selection))
        {
            Ok(()) => "Selection disconnected",
            Err(error) => error.message(),
        };
    }

    fn apply_positions(&mut self, result: Result<Vec<(NodeId, Position)>, GraphError>) {
        let revision = self.session().revision();
        self.status = match result.and_then(|moves| {
            self.workspace
                .edit()
                .and_then(|editing| editing.move_nodes(revision, moves))
        }) {
            Ok(()) => "Selection moved",
            Err(error) => error.message(),
        };
    }

    pub(super) fn move_selection(&mut self, anchor: NodeId, position: Position) {
        if self.selected() == Some(anchor) {
            self.commit(self.session().revision(), Edit::Move(anchor, position));
            return;
        }
        let result = (|| {
            let graph = self.session().graph();
            let origin = graph
                .node(anchor)
                .ok_or(GraphError::MissingNode)?
                .position();
            if self.selection.binary_search(&anchor).is_err() {
                return Err(GraphError::InvalidSelection);
            }
            let dx = i64::from(position.x()) - i64::from(origin.x());
            let dy = i64::from(position.y()) - i64::from(origin.y());
            let mut moves = Vec::new();
            moves
                .try_reserve_exact(self.selection.len())
                .map_err(|_| GraphError::Capacity)?;
            for id in &self.selection {
                let node = graph.node(*id).ok_or(GraphError::MissingNode)?;
                let x = i32::try_from(i64::from(node.position().x()) + dx)
                    .map_err(|_| GraphError::Exhausted)?;
                let y = i32::try_from(i64::from(node.position().y()) + dy)
                    .map_err(|_| GraphError::Exhausted)?;
                moves.push((*id, Position::new(x, y)));
            }
            Ok(moves)
        })();
        self.apply_positions(result);
    }

    pub(super) fn nudge_selection(&mut self, direction: Direction) {
        let Some(id) = self.selection.first().copied() else {
            return;
        };
        let Some(node) = self.session().graph().node(id) else {
            return;
        };
        let (dx, dy) = direction.delta(if self.snap { 20 } else { 4 });
        let origin = node.position();
        if let (Some(x), Some(y)) = (origin.x().checked_add(dx), origin.y().checked_add(dy)) {
            self.move_selection(id, Position::new(x, y));
        } else {
            self.status = GraphError::Exhausted.message();
        }
    }

    pub(super) fn arrange_selection(&mut self, arrangement: Arrangement) {
        let graph = self.session().graph();
        // With nothing to choose between, the whole graph is arranged.
        let all = matches!(arrangement, Arrangement::Auto) && self.selection.len() < 2;
        let result = if all {
            let all: Vec<NodeId> = graph.nodes().map(visual::graph::Node::id).collect();
            arrange(graph, &all, arrangement)
        } else {
            arrange(graph, &self.selection, arrangement)
        };
        self.apply_positions(result);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_paste_offsets_without_changing_context_position() -> Result<(), GraphError> {
        let mut studio = Studio::new()?;
        let original = studio.selected().ok_or(GraphError::MissingNode)?;
        let origin = studio
            .session()
            .graph()
            .node(original)
            .ok_or(GraphError::MissingNode)?
            .position();
        studio.copy_selection(false);
        for step in [PASTE_STEP, PASTE_STEP * 2] {
            studio.paste(None);
            let id = studio.selected().ok_or(GraphError::MissingNode)?;
            assert_eq!(
                studio
                    .session()
                    .graph()
                    .node(id)
                    .ok_or(GraphError::MissingNode)?
                    .position(),
                Position::new(origin.x() + step, origin.y() + step)
            );
        }
        let point = Position::new(800, 700);
        studio.paste(Some(point));
        let id = studio.selected().ok_or(GraphError::MissingNode)?;
        assert_eq!(
            studio
                .session()
                .graph()
                .node(id)
                .ok_or(GraphError::MissingNode)?
                .position(),
            point
        );
        studio.paste(None);
        let id = studio.selected().ok_or(GraphError::MissingNode)?;
        assert_eq!(
            studio
                .session()
                .graph()
                .node(id)
                .ok_or(GraphError::MissingNode)?
                .position(),
            Position::new(origin.x() + PASTE_STEP * 3, origin.y() + PASTE_STEP * 3)
        );
        Ok(())
    }

    #[test]
    fn refused_paste_preserves_cascade_selection_and_history() -> Result<(), GraphError> {
        let mut studio = Studio::new()?;
        let id = studio.selected().ok_or(GraphError::MissingNode)?;
        studio.commit(
            studio.session().revision(),
            Edit::Move(id, Position::new(i32::MAX, 0)),
        );
        studio.copy_selection(false);
        let revision = studio.session().revision();
        studio.paste(None);
        assert_eq!(studio.status, GraphError::Exhausted.message());
        assert_eq!(studio.session().revision(), revision);
        assert_eq!(studio.paste_offset, PASTE_STEP);
        assert_eq!(studio.selected(), Some(id));
        studio.paste(Some(Position::new(-1, -1)));
        assert_ne!(studio.selected(), Some(id));
        assert_eq!(studio.paste_offset, PASTE_STEP);
        Ok(())
    }

    #[test]
    fn auto_arrange_is_offered_with_nothing_selected_and_aligning_is_not() -> Result<(), GraphError>
    {
        use crate::studio::menu::Command;
        let mut studio = Studio::new()?;
        studio.selection.clear();
        assert!(
            Command::Arrange(Arrangement::Auto)
                .message(&studio)
                .is_some()
        );
        assert!(
            Command::Arrange(Arrangement::Left)
                .message(&studio)
                .is_none()
        );
        Ok(())
    }
}
