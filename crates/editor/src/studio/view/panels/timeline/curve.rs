//! Where the values of a track are in the height of its lane.

use crate::studio::contents::lane;
use iced::Color;
use visual::semantic::{Curve, Key, Track, TrackSort};

const MARGIN: f32 = 12.0;
/// How far from its key a handle is.
pub(super) const REACH: f32 = 38.0;
/// The places a curve is looked at to know its highest and lowest value.
const LOOKS: u16 = 64;

/// The values a lane has room for, and the pixels it has for them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Scale {
    top: f32,
    height: f32,
    pub low: f64,
    pub high: f64,
}

impl Scale {
    pub fn new(track: &Track, length: f64, (top, height): (f32, f32)) -> Self {
        let lanes = track.sort.lanes();
        let looked = (0..=LOOKS).map(|at| f64::from(at) / f64::from(LOOKS) * length);
        let times = looked.chain(track.keys.iter().map(|key| key.time.get()));
        let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
        for value in times.flat_map(|time| track.at(time).into_iter().take(lanes)) {
            (low, high) = (low.min(value), high.max(value));
        }
        if low > high {
            // A track without keys.
            (low, high) = (0.0, 1.0);
        }
        if high - low < 1e-9 {
            (low, high) = (low - 0.5, high + 0.5);
        }
        Self {
            top: top + MARGIN,
            height: height - 2.0 * MARGIN,
            low,
            high,
        }
    }

    pub fn y(&self, value: f64) -> f32 {
        let part = (self.high - value) / (self.high - self.low);
        self.top + self.height * part as f32
    }

    pub fn value(&self, y: f32) -> f64 {
        let part = f64::from((y - self.top) / self.height);
        let value = self.high - part * (self.high - self.low);
        // As many decimals as the height can tell apart.
        let digits = ((self.high - self.low) / 1000.0).log10().floor();
        let unit = 10_f64.powf(digits.clamp(-9.0, 12.0));
        (value / unit).round() * unit
    }

    /// How many pixels down a value that grows one a second goes in one
    /// second.
    fn steep(&self) -> f64 {
        -f64::from(self.height) / (self.high - self.low)
    }

    /// From a key to the handle of `slope` after it. The one before it is on
    /// the other side.
    pub fn handle(&self, slope: f64, second: f64) -> (f32, f32) {
        let (across, down) = (second, slope * self.steep());
        let long = across.hypot(down);
        let part = if long > 0.0 {
            f64::from(REACH) / long
        } else {
            0.0
        };
        ((across * part) as f32, (down * part) as f32)
    }

    /// The slope of a line that goes `across` and `down` from a key.
    pub fn slope(&self, (across, down): (f32, f32), second: f64) -> f64 {
        let seconds = f64::from(across) / second;
        let slope = f64::from(down) / self.steep() / seconds;
        (slope * 1000.0).round() / 1000.0
    }
}

pub(super) fn slopes(key: &Key, at: usize) -> Option<(f64, f64)> {
    match &key.curve {
        Curve::Cubic { arrive, leave } => Some((lane(arrive, at), lane(leave, at))),
        _ => None,
    }
}

/// The line of one part of a value.
pub(super) fn hue(sort: TrackSort, lane: usize) -> Color {
    let colors = crate::theme::colors();
    match (sort, lane) {
        (TrackSort::Float, _) => colors.data,
        (_, 0) => colors.red,
        (_, 1) => colors.green,
        (_, 2) => Color::from_rgb8(122, 162, 214),
        _ => colors.muted,
    }
}

#[cfg(test)]
mod tests {
    use super::{REACH, Scale};
    use visual::graph::{Float, SymbolId};
    use visual::semantic::{Lanes, Timeline, TrackSort};

    #[test]
    fn a_place_in_a_lane_is_the_value_that_is_drawn_there() -> Result<(), &'static str> {
        let mut held = Timeline::new(SymbolId::new(1));
        let id = held.add_track(TrackSort::Float, "v");
        let id = id.map_err(|error| error.message())?;
        for (time, value) in [(0.0, -2.0), (1.0, 6.0)] {
            let real = |value| Float::new(value).ok_or("no number");
            let mut lanes = Lanes::default();
            if let Some(first) = lanes.first_mut() {
                *first = real(value)?;
            }
            let added = held.add_key(id, real(time)?, lanes);
            added.map_err(|error| error.message())?;
        }
        let scale = Scale::new(held.track(id).ok_or("no track")?, 1.0, (50.0, 120.0));
        assert_eq!((scale.low, scale.high), (-2.0, 6.0));
        for value in [-2.0, 0.0, 1.5, 6.0] {
            assert!((scale.value(scale.y(value)) - value).abs() < 0.05);
        }
        for slope in [-8.0, 0.0, 3.0] {
            let handle = scale.handle(slope, 200.0);
            assert!((handle.0.hypot(handle.1) - REACH).abs() < 0.01);
            assert!((scale.slope(handle, 200.0) - slope).abs() < 0.01);
        }
        Ok(())
    }
}
