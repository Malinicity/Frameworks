//! The clip being keyed: its tracks as they are written in the fields, as the Animation panel
//! adds them one by one. What the values fit is decided by the engine when it is previewed.

use super::State;
use builder::{Call, Calls, Clip, Looping, PropertyValue, SceneEdit, Track};

const NO_TRACK: &str = "Write the node, the property and the keys of a track";
const BAD_KEYS: &str =
    "Write each key as time: value, apart by semicolons · such as 0: 0, 0; 1.2: 4, 0";
const BAD_CALLS: &str = "Write each call as time: arguments, apart by semicolons, with | between \
    arguments · such as 0.4: 1 | 0, 1, 0; 0.6:";
const BOTH: &str = "A track moves a property or calls a method, not both";

/// A track written for the clip: one that moves a property, or the calls of a node.
#[derive(Clone, Debug, PartialEq)]
pub enum Written {
    Moved(Track),
    Called(Calls),
}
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

/// The calls of `method`, each `time: argument | argument`, with none after the colon for none.
fn calls(method: &str, text: &str) -> Option<Vec<Call>> {
    let held = text.split(';').filter(|held| !held.trim().is_empty());
    let held = held.map(|held| {
        let (time, held) = held.split_once(':')?;
        let arguments = if held.trim().is_empty() {
            Vec::new()
        } else {
            held.split('|').map(value).collect::<Option<_>>()?
        };
        Some(Call {
            time: number(time)?,
            method: method.to_owned(),
            arguments,
        })
    });
    let held: Option<Vec<_>> = held.collect();
    held.filter(|held| !held.is_empty())
}

impl State {
    /// Whether anything is written in the fields of a track.
    fn track_written(&self) -> bool {
        let typed = &self.typed;
        let fields = [
            &typed.track,
            &typed.bone,
            &typed.property,
            &typed.method,
            &typed.keys,
        ];
        fields.iter().any(|held| !held.trim().is_empty())
    }

    /// The track the fields say.
    fn track(&self) -> Result<Written, String> {
        let typed = &self.typed;
        let node = typed.track.trim();
        let property = typed.property.trim();
        let method = typed.method.trim();
        let bone = typed.bone.trim();
        if !method.is_empty() && !(property.is_empty() && bone.is_empty()) {
            return Err(BOTH.to_owned());
        }
        let moved = property.is_empty() && method.is_empty();
        if node.is_empty() || moved || typed.keys.trim().is_empty() {
            return Err(NO_TRACK.to_owned());
        }
        if !method.is_empty() {
            return Ok(Written::Called(Calls {
                node: node.to_owned(),
                calls: calls(method, &typed.keys).ok_or_else(|| BAD_CALLS.to_owned())?,
            }));
        }
        Ok(Written::Moved(Track {
            node: node.to_owned(),
            bone: (!bone.is_empty()).then(|| bone.to_owned()),
            property: property.to_owned(),
            keys: keys(&typed.keys).ok_or_else(|| BAD_KEYS.to_owned())?,
        }))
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
                    &mut typed.method,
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
        // A clip that is kept holds its length when none is written.
        let length = if self.keep && self.typed.length.trim().is_empty() {
            None
        } else {
            Some(number(&self.typed.length).ok_or_else(|| NO_LENGTH.to_owned())?)
        };
        let mut written = self.tracks.clone();
        if written.is_empty() || self.track_written() {
            written.push(self.track()?);
        }
        let (mut tracks, mut calls) = (Vec::new(), Vec::new());
        for held in written {
            match held {
                Written::Moved(track) => tracks.push(track),
                Written::Called(held) => calls.push(held),
            }
        }
        Ok(SceneEdit::Key(Clip {
            player,
            name: name.to_owned(),
            length,
            looping: self.loops(),
            tracks,
            calls,
            keep: self.keep,
        }))
    }

    /// The loop the clip is keyed with, and the panel shows as chosen: a new clip plays once
    /// unless told otherwise, a kept one loops as it did until one is chosen.
    pub(crate) fn loops(&self) -> Option<Looping> {
        self.looping.or((!self.keep).then_some(Looping::Once))
    }
}
