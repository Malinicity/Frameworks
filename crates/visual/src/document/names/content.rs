//! The words of tables and timelines.

use super::Referring;
use crate::graph::Kind;
use crate::semantic::{Clock, TrackSort};

/// The kinds over one of them, which the newest schema has.
pub(super) const KINDS: [(Referring, &str); 3] = [
    (Kind::Row, "row="),
    (Kind::Rows, "rows="),
    (Kind::Timeline, "timeline="),
];

pub(in crate::document) const CLOCKS: [(Clock, &str); 2] =
    [(Clock::Idle, "idle"), (Clock::Physics, "physics")];

pub(in crate::document) const TRACKS: [(TrackSort, &str); 5] = [
    (TrackSort::Event, "event"),
    (TrackSort::Float, "float"),
    (TrackSort::Plane, "vector2"),
    (TrackSort::Solid, "vector3"),
    (TrackSort::Color, "color"),
];
