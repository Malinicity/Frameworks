//! Timelines: what changes with time in an object, as keys on tracks.

use super::ContentError;
use crate::graph::{Builtin, DataType, Float, Pin, SymbolId, ValueType};
use std::collections::BTreeSet;

pub const MAX_TRACKS: usize = 24;
pub const MAX_KEYS: usize = 256;
/// Most parts a key has: those of a color.
pub const MAX_LANES: usize = 4;
/// The first pin of the tracks of a timeline. Those below are its own.
const FIRST_TRACK: u8 = 16;

/// Which step of the engine moves it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Clock {
    #[default]
    Idle,
    Physics,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Timeline {
    /// The class whose objects each have one.
    pub owner: SymbolId,
    /// In seconds.
    pub length: Float,
    pub repeats: bool,
    pub starts: bool,
    pub clock: Clock,
    pub tracks: Vec<Track>,
    /// The identity of the next track and of the next key. One that was
    /// removed leaves its own behind.
    pub next_track: u8,
    pub next_key: u32,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TrackSort {
    Event,
    Float,
    Plane,
    Solid,
    Color,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Track {
    pub id: u8,
    pub name: Box<str>,
    pub sort: TrackSort,
    /// In order of time.
    pub keys: Vec<Key>,
}

pub type Lanes = [Float; MAX_LANES];

/// How the value goes from one key to the next.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Curve {
    Constant,
    #[default]
    Linear,
    /// The slope, in units per second, it arrives and leaves with.
    Cubic {
        arrive: Lanes,
        leave: Lanes,
    },
}

/// The parts past those of its track are zero, as are all those of an event.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Key {
    pub id: u32,
    pub time: Float,
    pub value: Lanes,
    pub curve: Curve,
}

impl TrackSort {
    pub const ALL: [Self; 5] = [
        Self::Float,
        Self::Plane,
        Self::Solid,
        Self::Color,
        Self::Event,
    ];

    pub const fn lanes(self) -> usize {
        match self {
            Self::Event => 0,
            Self::Float => 1,
            Self::Plane => 2,
            Self::Solid => 3,
            Self::Color => 4,
        }
    }

    /// What its output gives, and nothing for one that only continues.
    pub const fn ty(self) -> Option<DataType> {
        match self {
            Self::Event => None,
            Self::Float => Some(DataType::Float),
            Self::Plane => Some(DataType::Builtin(Builtin::Vector2)),
            Self::Solid => Some(DataType::Builtin(Builtin::Vector3)),
            Self::Color => Some(DataType::Builtin(Builtin::Color)),
        }
    }

    pub fn value(self) -> ValueType {
        self.ty().map_or(ValueType::Execution, DataType::value)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Event => "Event",
            Self::Float => "Float",
            Self::Plane => "Vector2",
            Self::Solid => "Vector3",
            Self::Color => "Color",
        }
    }
}

impl Track {
    pub const fn pin(&self) -> Pin {
        Pin::Slot(FIRST_TRACK.saturating_add(self.id))
    }

    /// Where the value `key` has is written: between the one before it and
    /// the one after, in order of time.
    pub fn sort_keys(&mut self) {
        self.keys
            .sort_by(|a, b| a.time.get().total_cmp(&b.time.get()));
    }

    /// The value at `time`: that of the nearest key outside of them, and what
    /// their curve gives between two. The game does the same.
    pub fn at(&self, time: f64) -> [f64; MAX_LANES] {
        let after = self.keys.partition_point(|key| key.time.get() <= time);
        let before = after.checked_sub(1).and_then(|at| self.keys.get(at));
        let held = |key: &Key| key.value.map(Float::get);
        match (before, self.keys.get(after)) {
            (None, None) => [0.0; MAX_LANES],
            (Some(key), None) | (None, Some(key)) => held(key),
            (Some(from), Some(to)) => {
                let (span, start, end) = (to.time.get() - from.time.get(), held(from), held(to));
                let part = (time - from.time.get()) / span;
                let leave = match from.curve {
                    Curve::Constant => return start,
                    Curve::Linear => None,
                    Curve::Cubic { leave, .. } => Some(leave.map(Float::get)),
                };
                let arrive = match to.curve {
                    Curve::Cubic { arrive, .. } => arrive.map(Float::get),
                    _ => std::array::from_fn(|lane| {
                        let pair = end.get(lane).zip(start.get(lane));
                        pair.map_or(0.0, |(end, start)| (end - start) / span)
                    }),
                };
                let of = |lanes: &[f64; MAX_LANES], lane| lanes.get(lane).map_or(0.0, |v| *v);
                std::array::from_fn(|lane| {
                    let (a, b) = (of(&start, lane), of(&end, lane));
                    match &leave {
                        None => a + (b - a) * part,
                        Some(leave) => {
                            let slopes = (of(leave, lane) * span, of(&arrive, lane) * span);
                            cubic((a, b), slopes, part)
                        }
                    }
                })
            }
        }
    }
}

/// The curve of Hermite between two values, with what each changes by in the
/// whole span.
fn cubic((a, b): (f64, f64), (leave, arrive): (f64, f64), part: f64) -> f64 {
    let (square, cube) = (part * part, part * part * part);
    (2.0 * cube - 3.0 * square + 1.0) * a
        + (cube - 2.0 * square + part) * leave
        + (3.0 * square - 2.0 * cube) * b
        + (cube - square) * arrive
}

impl Timeline {
    pub fn new(owner: SymbolId) -> Self {
        Self {
            owner,
            length: Float::FIVE,
            repeats: false,
            starts: false,
            clock: Clock::Idle,
            tracks: Vec::new(),
            next_track: 0,
            next_key: 0,
        }
    }

    pub fn track(&self, id: u8) -> Option<&Track> {
        self.tracks.iter().find(|track| track.id == id)
    }

    /// The track whose output is `pin`.
    pub fn track_at(&self, pin: Pin) -> Option<&Track> {
        self.tracks.iter().find(|track| track.pin() == pin)
    }

    pub fn add_track(&mut self, sort: TrackSort, name: &str) -> Result<u8, ContentError> {
        let id = self.next_track;
        let next = id
            .checked_add(1)
            .filter(|next| *next <= u8::MAX - FIRST_TRACK);
        let next = next.filter(|_| self.tracks.len() < MAX_TRACKS);
        self.next_track = next.ok_or(ContentError::TooManyTracks)?;
        self.tracks.push(Track {
            id,
            name: name.into(),
            sort,
            keys: Vec::new(),
        });
        Ok(id)
    }

    pub fn add_key(&mut self, track: u8, time: Float, value: Lanes) -> Result<u32, ContentError> {
        let id = self.next_key;
        let mut tracks = self.tracks.iter_mut();
        let held = tracks.find(|held| held.id == track);
        let held = held.ok_or(ContentError::Identity)?;
        self.next_key = id.checked_add(1).ok_or(ContentError::TooManyKeys)?;
        held.keys.push(Key {
            id,
            time,
            value,
            curve: Curve::default(),
        });
        held.sort_keys();
        Ok(id)
    }

    /// Whether it is one that can be kept and played.
    pub fn admit(&self) -> Result<(), ContentError> {
        let length = self.length.get();
        if length < 0.0 {
            return Err(ContentError::Length);
        }
        if length == 0.0 && self.repeats {
            return Err(ContentError::EndlessTurn);
        }
        if self.tracks.len() > MAX_TRACKS {
            return Err(ContentError::TooManyTracks);
        }
        let mut tracks = BTreeSet::new();
        let mut keys = BTreeSet::new();
        for track in &self.tracks {
            if track.id >= self.next_track || !tracks.insert(track.id) {
                return Err(ContentError::Identity);
            }
            track.admit(length)?;
            let own = |key: &Key| key.id < self.next_key && keys.insert(key.id);
            if !track.keys.iter().all(own) {
                return Err(ContentError::Identity);
            }
        }
        Ok(())
    }
}

impl Track {
    fn admit(&self, length: f64) -> Result<(), ContentError> {
        if self.keys.len() > MAX_KEYS {
            return Err(ContentError::TooManyKeys);
        }
        let used = self.sort.lanes();
        let spare = |lanes: &Lanes| lanes.iter().skip(used).all(|v| *v == Float::default());
        for key in &self.keys {
            if !(0.0..=length).contains(&key.time.get()) {
                return Err(ContentError::KeyTime);
            }
            let curve = match &key.curve {
                Curve::Cubic { arrive, leave } => spare(arrive) && spare(leave),
                _ => true,
            };
            if !curve || !spare(&key.value) {
                return Err(ContentError::Identity);
            }
        }
        for pair in self.keys.windows(2) {
            let [first, second] = pair else { continue };
            let (first, second) = (first.time.get(), second.time.get());
            if first > second {
                return Err(ContentError::Identity);
            }
            if first == second && self.sort != TrackSort::Event {
                return Err(ContentError::RepeatedKey);
            }
        }
        Ok(())
    }
}
