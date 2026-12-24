//! The panel of a timeline: what is chosen in it, where its head is, and what
//! each gesture and field changes.

use super::number;
use crate::studio::Studio;
use visual::graph::Float;
use visual::semantic::{
    Clock, Curve, Held, Key, Lanes, MAX_LANES, Timeline, Track, TrackSort, is_row_name,
};

/// A part of the panel that is typed. A lane is one part of a value.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Part {
    Length,
    Track,
    Time,
    Value(usize),
    Arrive(usize),
    Leave(usize),
}

/// How a key goes to the next, without its slopes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Bend {
    Constant,
    Linear,
    Cubic,
}

impl Bend {
    pub const ALL: [Self; 3] = [Self::Constant, Self::Linear, Self::Cubic];

    pub const fn of(curve: &Curve) -> Self {
        match curve {
            Curve::Constant => Self::Constant,
            Curve::Linear => Self::Linear,
            Curve::Cubic { .. } => Self::Cubic,
        }
    }
}

impl std::fmt::Display for Bend {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Constant => "Constant",
            Self::Linear => "Linear",
            Self::Cubic => "Cubic",
        })
    }
}

/// What dragging a key or one of its handles does to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Move {
    /// To a time, and one part of its value with it.
    To(f64, Option<(usize, f64)>),
    /// The slope of one part, the same before and after.
    Slope(usize, f64),
}

#[derive(Clone, Debug)]
pub enum Msg {
    Type(Part, String),
    Commit(Part),
    Repeats(bool),
    Starts(bool),
    Clock(Clock),
    AddTrack(TrackSort),
    Track(u8),
    RaiseTrack,
    RemoveTrack,
    Head(f64),
    Key(u8, u32),
    AddKey(u8, f64),
    Drop(u8, u32, Move),
    Bend(Bend),
    RemoveKey,
}

#[derive(Default)]
pub struct State {
    pub track: Option<u8>,
    pub key: Option<u32>,
    /// The time whose values are shown.
    pub head: f64,
    typed: Option<(Part, String)>,
}

impl State {
    pub fn forget_typed(&mut self) {
        self.typed = None;
    }
}

fn real(value: f64) -> Result<Float, &'static str> {
    Float::new(value).ok_or("That is past what a number holds")
}

fn set(lanes: &mut Lanes, at: usize, value: Float) {
    if let Some(lane) = lanes.get_mut(at) {
        *lane = value;
    }
}

pub fn lane(lanes: &Lanes, at: usize) -> f64 {
    lanes.get(at).map_or(0.0, |held| held.get())
}

/// Do to a key of `track` what a gesture says.
pub fn moved(track: &mut Track, id: u32, change: Move) -> Result<(), &'static str> {
    let key = track.keys.iter_mut().find(|key| key.id == id);
    let key = key.ok_or(NO_KEY)?;
    match change {
        Move::To(time, value) => {
            key.time = real(time)?;
            if let Some((at, value)) = value {
                set(&mut key.value, at, real(value)?);
            }
        }
        Move::Slope(at, slope) => {
            if let Curve::Cubic { arrive, leave } = &mut key.curve {
                set(arrive, at, real(slope)?);
                set(leave, at, real(slope)?);
            }
        }
    }
    track.sort_keys();
    Ok(())
}

/// The slopes that join the key at `at` with those beside it smoothly, and
/// flat ones at either end.
fn smooth(track: &Track, at: usize) -> Lanes {
    let before = at.checked_sub(1).and_then(|at| track.keys.get(at));
    let Some((before, after)) = before.zip(track.keys.get(at + 1)) else {
        return Lanes::default();
    };
    let span = after.time.get() - before.time.get();
    let mut slopes = Lanes::default();
    for at in 0..MAX_LANES {
        let rise = lane(&after.value, at) - lane(&before.value, at);
        if let Some(slope) = Float::new(rise / span) {
            set(&mut slopes, at, slope);
        }
    }
    slopes
}

const NO_TRACK: &str = "Choose a track first";
const NO_KEY: &str = "Choose a key first";

impl State {
    /// The track and the key that are chosen, if the timeline has them.
    pub fn chosen<'a>(&self, held: &'a Timeline) -> (Option<&'a Track>, Option<&'a Key>) {
        let track = self.track.and_then(|id| held.track(id));
        let key = track.zip(self.key);
        let key = key.and_then(|(track, id)| track.keys.iter().find(|key| key.id == id));
        (track, key)
    }

    /// What the field of `part` shows: what is typed, or what is held.
    pub fn text(&self, held: &Timeline, part: Part) -> String {
        if let Some((typed, text)) = &self.typed
            && *typed == part
        {
            return text.clone();
        }
        let (track, key) = self.chosen(held);
        let slope = |arriving: bool, at| match key.map(|key| &key.curve) {
            Some(Curve::Cubic { arrive, leave }) => {
                Some(lane(if arriving { arrive } else { leave }, at))
            }
            _ => None,
        };
        let shown = match part {
            Part::Track => return track.map(|track| &*track.name).into_iter().collect(),
            Part::Length => Some(held.length.get()),
            Part::Time => key.map(|key| key.time.get()),
            Part::Value(at) => key.map(|key| lane(&key.value, at)),
            Part::Arrive(at) => slope(true, at),
            Part::Leave(at) => slope(false, at),
        };
        shown.map(|shown| shown.to_string()).into_iter().collect()
    }
}

fn typed(
    held: &mut Timeline,
    state: (u8, u32),
    part: Part,
    text: &str,
) -> Result<(), &'static str> {
    let (track, key) = state;
    if part == Part::Length {
        held.length = number(text)?;
        return Ok(());
    }
    let track = held.tracks.iter_mut().find(|held| held.id == track);
    let track = track.ok_or(NO_TRACK)?;
    if part == Part::Track {
        let name = text.trim();
        if !is_row_name(name) {
            return Err("A track name has 1–64 characters");
        }
        track.name = name.into();
        return Ok(());
    }
    let value = number(text)?;
    if let Part::Time | Part::Value(_) = part {
        let now = track.keys.iter().find(|held| held.id == key);
        let now = now.ok_or(NO_KEY)?.time.get();
        let change = match part {
            Part::Value(at) => Move::To(now, Some((at, value.get()))),
            _ => Move::To(value.get(), None),
        };
        return moved(track, key, change);
    }
    let held = track.keys.iter_mut().find(|held| held.id == key);
    if let Curve::Cubic { arrive, leave } = &mut held.ok_or(NO_KEY)?.curve {
        match part {
            Part::Arrive(at) => set(arrive, at, value),
            Part::Leave(at) => set(leave, at, value),
            _ => {}
        }
    }
    Ok(())
}

impl Studio {
    fn alter_time(
        &mut self,
        status: &'static str,
        change: impl FnOnce(&mut Timeline) -> Result<(), &'static str>,
    ) -> bool {
        self.alter(status, |held| match held {
            Held::Timeline(held) => change(held),
            Held::Table(_)
            | Held::Dialogue(_)
            | Held::StateTree(_)
            | Held::Query(_)
            | Held::Widget(_)
            | Held::Animation(_) => Ok(()),
        })
    }

    pub(super) fn time_message(&mut self, message: Msg) {
        let Some(now) = self.content().and_then(|held| held.timeline()) else {
            return;
        };
        let length = now.length.get();
        let (track, key) = self.contents.strip.chosen(now);
        // Nothing chosen is an identity nothing has.
        let key = key.map_or(u32::MAX, |key| key.id);
        let track = track.map_or(u8::MAX, |track| track.id);
        if !matches!(message, Msg::Type(..) | Msg::Commit(_) | Msg::Head(_)) {
            self.contents.strip.typed = None;
        }
        let of = move |held: &Track| held.id == track;
        match message {
            Msg::Type(part, text) => self.contents.strip.typed = Some((part, text)),
            Msg::Commit(part) => {
                let held = self.contents.strip.typed.as_ref();
                let Some((_, text)) = held.filter(|(held, _)| *held == part) else {
                    return;
                };
                let text = text.clone();
                self.alter_time("Timeline changed", |held| {
                    typed(held, (track, key), part, &text)
                });
                // What was refused stays typed, beside the reason.
                if self.declarations.error.is_none() {
                    self.contents.strip.typed = None;
                }
            }
            Msg::Repeats(repeats) => {
                self.alter_time("Timeline changed", |held| {
                    held.repeats = repeats;
                    Ok(())
                });
            }
            Msg::Starts(starts) => {
                self.alter_time("Timeline changed", |held| {
                    held.starts = starts;
                    Ok(())
                });
            }
            Msg::Clock(clock) => {
                self.alter_time("Timeline changed", |held| {
                    held.clock = clock;
                    Ok(())
                });
            }
            Msg::AddTrack(sort) => {
                let mut added = None;
                self.alter_time("Track added", |held| {
                    let names = (1_usize..).map(|at| match at {
                        1 => String::from(sort.label()),
                        at => [sort.label(), " ", &at.to_string()].concat(),
                    });
                    let taken = |name: &str| held.tracks.iter().any(|track| *track.name == *name);
                    let name = names
                        .filter(|name| !taken(name))
                        .take(1)
                        .collect::<String>();
                    let id = held.add_track(sort, &name);
                    added = Some(id.map_err(|error| error.message())?);
                    Ok(())
                });
                self.contents.strip.track = added;
                self.contents.strip.key = None;
            }
            Msg::Track(id) => {
                self.contents.strip.track = Some(id);
                self.contents.strip.key = None;
            }
            Msg::RaiseTrack => {
                self.alter_time("Track moved", |held| {
                    let at = held.tracks.iter().position(of);
                    let at = at.ok_or(NO_TRACK)?;
                    let above = at.checked_sub(1).ok_or("It is the first track")?;
                    held.tracks.swap(above, at);
                    Ok(())
                });
            }
            Msg::RemoveTrack => {
                self.alter_time("Track deleted · Ctrl+Z restores it", |held| {
                    let at = held.tracks.iter().position(of);
                    held.tracks.remove(at.ok_or(NO_TRACK)?);
                    Ok(())
                });
            }
            Msg::Head(time) => self.contents.strip.head = time.clamp(0.0, length),
            Msg::Key(track, key) => {
                self.contents.strip.track = Some(track);
                self.contents.strip.key = Some(key);
            }
            Msg::AddKey(track, time) => {
                let mut added = None;
                self.alter_time("Key added", |held| {
                    let found = held.track(track).ok_or(NO_TRACK)?;
                    let mut value = Lanes::default();
                    for (lane, shown) in value.iter_mut().zip(found.at(time)) {
                        *lane = real(shown)?;
                    }
                    let id = held.add_key(track, real(time)?, value);
                    added = Some(id.map_err(|error| error.message())?);
                    Ok(())
                });
                self.contents.strip.track = Some(track);
                self.contents.strip.key = added;
            }
            Msg::Drop(track, key, change) => {
                self.alter_time("Key changed", |held| {
                    let track = held.tracks.iter_mut().find(|held| held.id == track);
                    moved(track.ok_or(NO_TRACK)?, key, change)
                });
            }
            Msg::Bend(bend) => {
                self.alter_time("Key changed", |held| {
                    let track = held.tracks.iter_mut().find(|held| of(held));
                    let track = track.ok_or(NO_TRACK)?;
                    let at = track.keys.iter().position(|held| held.id == key);
                    let at = at.ok_or(NO_KEY)?;
                    let slopes = smooth(track, at);
                    if let Some(key) = track.keys.get_mut(at) {
                        key.curve = match bend {
                            Bend::Constant => Curve::Constant,
                            Bend::Linear => Curve::Linear,
                            Bend::Cubic => Curve::Cubic {
                                arrive: slopes,
                                leave: slopes,
                            },
                        };
                    }
                    Ok(())
                });
            }
            Msg::RemoveKey => {
                self.alter_time("Key deleted · Ctrl+Z restores it", |held| {
                    let track = held.tracks.iter_mut().find(|held| of(held));
                    let keys = &mut track.ok_or(NO_TRACK)?.keys;
                    keys.retain(|held| held.id != key);
                    Ok(())
                });
            }
        }
    }
}
