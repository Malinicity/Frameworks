//! The clip being keyed: its tracks as they are written in the fields, as the Animation panel
//! adds them one by one. What the values fit is decided by the engine when it is previewed.

use super::State;
use builder::{Clip, PropertyValue, SceneEdit, Track};

const NO_TRACK: &str = "Write the node, the property and the keys of a track";
const BAD_KEYS: &str =
    "Write each key as time: value, apart by semicolons · such as 0: 0, 0; 1.2: 4, 0";
const NO_CLIP: &str = "Write the name of the clip";
const NO_LENGTH: &str = "Write the length of the clip in seconds";

fn number(text: &str) -> Option<f64> {
    text.trim()
        .parse()
        .ok()
        .filter(|held: &f64| held.is_finite())
}

/// What a key holds: numbers apart by commas, `true` or `false`, or text, which quotes keep
/// from being read as one of those.
fn value(text: &str) -> Option<PropertyValue> {
    let text = text.trim();
    let quoted = text
        .strip_prefix('"')
        .and_then(|held| held.strip_suffix('"'));
    if let Some(held) = quoted {
        return Some(PropertyValue::Text(held.to_owned()));
    }
    if text.contains(',') {
        let held: Option<Vec<f64>> = text.split(',').map(number).collect();
        return held.map(PropertyValue::Numbers);
    }
    if let Ok(held) = text.parse::<bool>() {
        return Some(PropertyValue::Bool(held));
    }
    if let Ok(held) = text.parse::<i64>() {
        return Some(PropertyValue::Int(held));
    }
    let held = number(text).map(PropertyValue::Float);
    held.or_else(|| (!text.is_empty()).then(|| PropertyValue::Text(text.to_owned())))
}

fn keys(text: &str) -> Option<Vec<(f64, PropertyValue)>> {
    let held = text.split(';').filter(|held| !held.trim().is_empty());
    let held = held.map(|held| {
        let (time, held) = held.split_once(':')?;
        Some((number(time)?, value(held)?))
    });
    let held: Option<Vec<_>> = held.collect();
    held.filter(|held| !held.is_empty())
}

impl State {
    /// Whether anything is written in the fields of a track.
    fn track_written(&self) -> bool {
        let typed = &self.typed;
        let fields = [&typed.track, &typed.bone, &typed.property, &typed.keys];
        fields.iter().any(|held| !held.trim().is_empty())
    }

    /// The track the fields say.
    fn track(&self) -> Result<Track, String> {
        let typed = &self.typed;
        let node = typed.track.trim();
        let property = typed.property.trim();
        if node.is_empty() || property.is_empty() || typed.keys.trim().is_empty() {
            return Err(NO_TRACK.to_owned());
        }
        let bone = typed.bone.trim();
        Ok(Track {
            node: node.to_owned(),
            bone: (!bone.is_empty()).then(|| bone.to_owned()),
            property: property.to_owned(),
            keys: keys(&typed.keys).ok_or_else(|| BAD_KEYS.to_owned())?,
        })
    }

    /// Keep the track of the fields for the clip, and leave them for the next one.
    pub(super) fn add_track(&mut self) {
        match self.track() {
            Ok(track) => {
                self.tracks.push(track);
                let typed = &mut self.typed;
                for held in [
                    &mut typed.track,
                    &mut typed.bone,
                    &mut typed.property,
                    &mut typed.keys,
                ] {
                    held.clear();
                }
                self.note = None;
            }
            Err(why) => self.note = Some(why),
        }
    }

    /// The edit that keys the clip on the player at `player`: the tracks that were added, and
    /// the one still in the fields.
    pub(super) fn keyed(&self, player: String) -> Result<SceneEdit, String> {
        let name = self.typed.clip.trim();
        if name.is_empty() {
            return Err(NO_CLIP.to_owned());
        }
        let length = number(&self.typed.length).ok_or_else(|| NO_LENGTH.to_owned())?;
        let mut tracks = self.tracks.clone();
        if tracks.is_empty() || self.track_written() {
            tracks.push(self.track()?);
        }
        Ok(SceneEdit::Key(Clip {
            player,
            name: name.to_owned(),
            length,
            looping: self.looping,
            tracks,
        }))
    }
}
