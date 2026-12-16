use super::{GraphError, NodeId, Position, Revision};

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct FrameId(pub(super) usize);

impl FrameId {
    pub const fn number(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct FrameRect {
    position: Position,
    width: u32,
    height: u32,
}

impl FrameRect {
    pub const MIN_WIDTH: u32 = 158;
    pub const MIN_HEIGHT: u32 = 80;
    pub const MAX_SIZE: u32 = 32_768;

    pub fn new(position: Position, width: u32, height: u32) -> Result<Self, GraphError> {
        if !(Self::MIN_WIDTH..=Self::MAX_SIZE).contains(&width)
            || !(Self::MIN_HEIGHT..=Self::MAX_SIZE).contains(&height)
            || i64::from(position.x()) + i64::from(width) > i64::from(i32::MAX)
            || i64::from(position.y()) + i64::from(height) > i64::from(i32::MAX)
        {
            return Err(GraphError::InvalidFrameSize);
        }
        Ok(Self {
            position,
            width,
            height,
        })
    }

    pub const fn position(self) -> Position {
        self.position
    }
    pub const fn width(self) -> u32 {
        self.width
    }
    pub const fn height(self) -> u32 {
        self.height
    }

    pub fn at(self, position: Position) -> Result<Self, GraphError> {
        Self::new(position, self.width, self.height)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MembershipEdit {
    Attach,
    Detach,
}

#[derive(Debug, Eq, PartialEq)]
pub struct CommentFrame {
    pub(super) id: FrameId,
    pub(super) title: Box<str>,
    pub(super) rect: FrameRect,
    pub(super) members: Vec<NodeId>,
    pub(super) appearance: Revision,
}

impl CommentFrame {
    pub const fn id(&self) -> FrameId {
        self.id
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub const fn rect(&self) -> FrameRect {
        self.rect
    }
    pub fn has_member(&self, id: NodeId) -> bool {
        self.members.binary_search(&id).is_ok()
    }

    pub const fn appearance_revision(&self) -> Revision {
        self.appearance
    }
}
