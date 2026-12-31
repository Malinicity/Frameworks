use super::{Change, GraphError, Revision, Session, valid_title};
use crate::graph::fragment::{FramePaste, validate_selection};
use crate::graph::{CommentFrame, FrameId, FrameRect, MembershipEdit, NodeId, Position};

impl Session {
    pub fn add_frame(
        &mut self,
        expected: Revision,
        title: &str,
        rect: FrameRect,
        members: &[NodeId],
    ) -> Result<FrameId, GraphError> {
        let revision = self.admit_edit(expected)?;
        let title = valid_title(title)?;
        if !members.is_empty() {
            validate_selection(&self.graph, members)?;
        }
        if self.graph.frames.len() == self.node_limit {
            return Err(GraphError::Capacity);
        }
        let mut owned = Vec::new();
        owned
            .try_reserve_exact(members.len())
            .map_err(|_| GraphError::Capacity)?;
        owned.extend_from_slice(members);
        let id = FrameId(self.graph.frames.len());
        let frame = CommentFrame {
            id,
            title: Box::from(title),
            rect,
            members: owned,
            appearance: revision,
        };
        self.room_for_frames(id.0 + 1)?;
        self.graph.frames.push(None);
        self.record(
            Change::FramePresence {
                id,
                alternate: Some(frame),
            },
            revision,
        )?;
        Ok(id)
    }

    pub fn delete_frame(&mut self, expected: Revision, id: FrameId) -> Result<(), GraphError> {
        let revision = self.admit_edit(expected)?;
        self.graph.frame(id).ok_or(GraphError::MissingFrame)?;
        self.record(
            Change::FramePresence {
                id,
                alternate: None,
            },
            revision,
        )
    }

    pub fn rename_frame(
        &mut self,
        expected: Revision,
        id: FrameId,
        title: &str,
    ) -> Result<(), GraphError> {
        let revision = self.admit_edit(expected)?;
        let title = valid_title(title)?;
        if self
            .graph
            .frame(id)
            .ok_or(GraphError::MissingFrame)?
            .title()
            == title
        {
            return Err(GraphError::NoChange);
        }
        self.record(
            Change::FrameTitle {
                id,
                alternate: Box::from(title),
            },
            revision,
        )
    }

    /// Membership is explicit, independent of frame geometry. Existing absent
    /// identities remain reserved so undoing a node deletion restores membership.
    pub fn edit_frame_members(
        &mut self,
        expected: Revision,
        id: FrameId,
        edit: MembershipEdit,
        selection: &[NodeId],
    ) -> Result<(), GraphError> {
        let revision = self.admit_edit(expected)?;
        let frame = self.graph.frame(id).ok_or(GraphError::MissingFrame)?;
        validate_selection(&self.graph, selection)?;
        let changed = selection
            .iter()
            .filter(|node| frame.has_member(**node) == (edit == MembershipEdit::Detach))
            .count();
        if changed == 0 {
            return Err(GraphError::NoChange);
        }
        let size = match edit {
            MembershipEdit::Attach => frame.members.len().checked_add(changed),
            MembershipEdit::Detach => frame.members.len().checked_sub(changed),
        }
        .ok_or(GraphError::Exhausted)?;
        let mut alternate = Vec::new();
        alternate
            .try_reserve_exact(size)
            .map_err(|_| GraphError::Capacity)?;
        match edit {
            MembershipEdit::Attach => {
                alternate.extend_from_slice(&frame.members);
                alternate.extend(
                    selection
                        .iter()
                        .copied()
                        .filter(|node| !frame.has_member(*node)),
                );
                alternate.sort_unstable();
            }
            MembershipEdit::Detach => {
                alternate.extend(
                    frame
                        .members
                        .iter()
                        .copied()
                        .filter(|node| selection.binary_search(node).is_err()),
                );
            }
        }
        self.record(Change::FrameMembers { id, alternate }, revision)
    }

    pub fn layout_frame(
        &mut self,
        expected: Revision,
        id: FrameId,
        rect: FrameRect,
    ) -> Result<(), GraphError> {
        let revision = self.admit_edit(expected)?;
        let original = self.graph.frame(id).ok_or(GraphError::MissingFrame)?.rect();
        if original == rect {
            return Err(GraphError::NoChange);
        }
        let dx = i64::from(rect.position().x()) - i64::from(original.position().x());
        let dy = i64::from(rect.position().y()) - i64::from(original.position().y());
        let mut moves = Vec::new();
        if dx != 0 || dy != 0 {
            moves
                .try_reserve_exact(self.graph.frame_members(id).count())
                .map_err(|_| GraphError::Capacity)?;
            for node in self.graph.frame_members(id) {
                let x = i32::try_from(i64::from(node.position().x()) + dx)
                    .map_err(|_| GraphError::Exhausted)?;
                let y = i32::try_from(i64::from(node.position().y()) + dy)
                    .map_err(|_| GraphError::Exhausted)?;
                moves.push((node.id(), Position::new(x, y)));
            }
        }
        self.record(
            Change::FrameLayout {
                id,
                alternate: rect,
                moves,
            },
            revision,
        )
    }
}

impl Session {
    /// The changes that add `frames` around the nodes `ids`, which are the
    /// captured nodes in capture order as they are inserted.
    pub(super) fn pasted_frames(
        &self,
        frames: &FramePaste,
        ids: &[NodeId],
        revision: Revision,
    ) -> Result<Vec<Change>, GraphError> {
        let first = self.graph.frames.len();
        if first + frames.frames.len() > self.node_limit {
            return Err(GraphError::Capacity);
        }
        let mut changes = Vec::new();
        for (index, captured) in frames.frames.iter().enumerate() {
            let members = captured.members.iter();
            let members = members.map(|member| ids.get(*member).copied());
            let members: Option<Vec<NodeId>> = members.collect();
            let id = FrameId(first + index);
            changes.push(Change::FramePresence {
                id,
                alternate: Some(CommentFrame {
                    id,
                    title: captured.title.clone(),
                    rect: captured.rect,
                    members: members.ok_or(GraphError::MissingNode)?,
                    appearance: revision,
                }),
            });
        }
        Ok(changes)
    }

    /// The frames that keep, in place of a node that leaves, the one that
    /// takes its place.
    pub(super) fn inherited_frames(
        &self,
        heirs: &[(NodeId, usize)],
        ids: &[NodeId],
    ) -> Result<Vec<Change>, GraphError> {
        let mut changes = Vec::new();
        for frame in self.graph.frames() {
            let mut members = frame.members.clone();
            for (leaves, index) in heirs {
                if let Ok(at) = members.binary_search(leaves) {
                    members.remove(at);
                    members.push(*ids.get(*index).ok_or(GraphError::MissingNode)?);
                }
            }
            if members != frame.members {
                members.sort_unstable();
                changes.push(Change::FrameMembers {
                    id: frame.id,
                    alternate: members,
                });
            }
        }
        Ok(changes)
    }

    /// Record `change` and the frames that come with it as one history entry.
    pub(super) fn record_with_frames(
        &mut self,
        change: Change,
        frames: Vec<Change>,
        revision: Revision,
    ) -> Result<(), GraphError> {
        if frames.is_empty() {
            return self.record(change, revision);
        }
        let new = |step: &&Change| matches!(step, Change::FramePresence { .. });
        let slots = self.graph.frames.len() + frames.iter().filter(new).count();
        self.room_for_frames(slots)?;
        self.graph.frames.resize_with(slots, || None);
        let mut steps = Vec::from([change]);
        steps.extend(frames);
        for step in &mut steps {
            step.toggle(&mut self.graph, revision)?;
        }
        self.push(Change::Batch { steps, done: true }, revision)
    }
}
