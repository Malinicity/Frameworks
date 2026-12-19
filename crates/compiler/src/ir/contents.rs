//! What a program holds as constant data: tables and timelines.

use super::{Const, Qual};
use crate::origin::SiteId;

/// A table that some node reads.
#[derive(Clone, Debug, PartialEq)]
pub struct Table {
    pub id: Qual,
    /// The structure of its rows.
    pub of: Qual,
    pub rows: Vec<(String, Const)>,
    /// What is handed out where there is no row of the name.
    pub start: Const,
}

/// A timeline that each object of a class has.
#[derive(Clone, Debug, PartialEq)]
pub struct Timeline {
    pub id: Qual,
    pub held: visual::semantic::Timeline,
    pub site: SiteId,
}

/// When a timeline runs something.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Moment {
    /// Each step it moved in.
    Updated,
    /// Once, when it got to its end.
    Finished,
    /// When it passes a key of this track.
    Event(u8),
}
