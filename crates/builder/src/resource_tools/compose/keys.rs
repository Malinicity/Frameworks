//! A clip an edit keys on a player, as the Animation panel does: each track
//! moves one property of a node or one bone of a skeleton through its keys, or
//! calls methods of a node at their times. The clip is kept in the scene.

use super::super::quote;
use super::value::PropertyValue;

/// What a clip does when it reaches its length.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Looping {
    #[default]
    Once,
    Linear,
    PingPong,
}

impl Looping {
    const fn word(self) -> &'static str {
        match self {
            Self::Once => "none",
            Self::Linear => "linear",
            Self::PingPong => "pingpong",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// The node it moves, by its place from the root of the scene.
    pub node: String,
    /// The bone of a `Skeleton3D` it moves; none for a property of the node.
    /// The property of a bone is `position`, `rotation` or `scale`, three
    /// numbers each, a rotation in radians.
    pub bone: Option<String>,
    pub property: String,
    /// Each time in seconds with the value held at it.
    pub keys: Vec<(f64, PropertyValue)>,
}

/// One method called as the clip passes its time.
#[derive(Clone, Debug, PartialEq)]
pub struct Call {
    /// In seconds.
    pub time: f64,
    pub method: String,
    pub arguments: Vec<PropertyValue>,
}

/// A call method track: what is called on one node as the clip plays.
#[derive(Clone, Debug, PartialEq)]
pub struct Calls {
    /// The node called, by its place from the root of the scene.
    pub node: String,
    pub calls: Vec<Call>,
}

/// A clip of the unnamed library of a player.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub player: String,
    pub name: String,
    /// In seconds. A new clip needs one; a kept clip holds its own when none is given.
    pub length: Option<f64>,
    /// A new clip plays once when none is given; a kept clip loops as it did.
    pub looping: Option<Looping>,
    pub tracks: Vec<Track>,
    pub calls: Vec<Calls>,
    /// Keep the tracks of the clip already there: each given one takes the place of the
    /// track that moves the same thing, or is added. Without it the clip is replaced.
    pub keep: bool,
}

impl Clip {
    /// Whether every time and number of it can be written.
    pub(super) fn finite(&self) -> bool {
        let mut keys = self.tracks.iter().flat_map(|track| &track.keys);
        let mut calls = self.calls.iter().flat_map(|track| &track.calls);
        self.length.is_none_or(f64::is_finite)
            && keys.all(|(time, value)| time.is_finite() && value.finite())
            && calls.all(|call| {
                call.time.is_finite() && call.arguments.iter().all(PropertyValue::finite)
            })
    }

    /// The edit as the engine is told it.
    pub(super) fn written(&self) -> String {
        let moved = self.tracks.iter().map(track);
        let tracks: Vec<String> = moved.chain(self.calls.iter().map(calls)).collect();
        let length = self
            .length
            .map_or_else(String::new, |held| held.to_string());
        list(&[
            quote("key_animation"),
            quote(&self.player),
            quote(&self.name),
            quote(&length),
            quote(self.looping.map_or("", Looping::word)),
            list(&tracks),
            quote(&self.keep.to_string()),
        ])
    }
}

fn list(held: &[String]) -> String {
    ["[", &held.join(","), "]"].concat()
}

fn track(held: &Track) -> String {
    let keys: Vec<String> = held
        .keys
        .iter()
        .map(|(time, value)| list(&[quote(&time.to_string()), value.written()]))
        .collect();
    list(&[
        quote(&held.node),
        quote(held.bone.as_deref().map_or("", |bone| bone)),
        quote(&held.property),
        list(&keys),
    ])
}

/// Two items, which tells it from a track of values.
fn calls(held: &Calls) -> String {
    let calls: Vec<String> = held
        .calls
        .iter()
        .map(|call| {
            let arguments: Vec<String> =
                call.arguments.iter().map(PropertyValue::written).collect();
            list(&[
                quote(&call.time.to_string()),
                quote(&call.method),
                list(&arguments),
            ])
        })
        .collect();
    list(&[quote(&held.node), list(&calls)])
}
