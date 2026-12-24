//! What the chosen state or layer plays, the other fields of a layer and the
//! root motion, as edits of the machine.

use super::{Chosen, Msg, Typed, marks};
use crate::studio::contents::number;
use visual::graph::Float;
use visual::semantic::{
    Animation, AnimationEdit, AnimationLayer, AnimationMotion, BlendAxes, BlendPoint, BlendSpace,
    LayerWeight, ParameterValue, PartId, RootMotion,
};

const NOT_A_WEIGHT: &str = "Write a weight from 0 to 1";

/// The places a new point of two axes is put at, the first one free.
const PLACES: [(f64, f64); 5] = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)];

/// The state or layer that the fields are about, with what it plays.
pub const fn played<'a>(chosen: Chosen<'a>) -> Option<(PartId, &'a AnimationMotion)> {
    match chosen {
        Chosen::State(held) => Some((held.id, &held.motion)),
        Chosen::Layer(held) => Some((held.id, &held.motion)),
        _ => None,
    }
}

/// What the field of a motion shows.
pub fn shown(part: Typed, chosen: Chosen<'_>) -> String {
    let motion = played(chosen).map(|(_, motion)| motion);
    let space = motion.and_then(AnimationMotion::space);
    let point = |at: u8| space.and_then(|space| space.points.get(usize::from(at)));
    let found = match (part, motion) {
        (Typed::Clip, Some(AnimationMotion::Clip(clip))) => Some(clip.to_string()),
        (Typed::PointClip(at), _) => point(at).map(|point| point.clip.to_string()),
        (Typed::PointX(at), _) => point(at).map(|point| point.x.get().to_string()),
        (Typed::PointY(at), _) => point(at).map(|point| point.y.get().to_string()),
        _ => None,
    };
    found.into_iter().collect()
}

fn first_number(machine: &Animation, but: Option<PartId>) -> Option<PartId> {
    let numbers = machine.parameters.iter();
    let mut numbers = numbers.filter(|held| matches!(held.start, ParameterValue::Number(_)));
    let found = numbers.find(|held| Some(held.id) != but);
    found.map(|held| held.id)
}

/// `motion` with `count` axes, keeping what the other form can hold.
fn reshaped(machine: &Animation, motion: &AnimationMotion, count: usize) -> AnimationMotion {
    let (x, mut points) = match motion {
        AnimationMotion::Clip(clip) => {
            let point = BlendPoint {
                clip: clip.clone(),
                x: Float::ZERO,
                y: Float::ZERO,
            };
            let points = (!clip.is_empty()).then_some(point);
            (first_number(machine, None), Vec::from_iter(points))
        }
        AnimationMotion::Space(space) => {
            let [x, _] = space.axes.parameters();
            (x, space.points.clone())
        }
        // An alias plays nothing, whatever is asked.
        AnimationMotion::Alias(_) => return motion.clone(),
    };
    let axes = match count {
        0 => {
            let clip = points
                .first()
                .map_or_else(Box::default, |point| point.clip.clone());
            return AnimationMotion::Clip(clip);
        }
        1 => {
            // On a line the points that differ only in height would meet.
            let mut taken: Vec<Float> = Vec::new();
            points.retain(|point| {
                let free = !taken.contains(&point.x);
                taken.push(point.x);
                free
            });
            for point in &mut points {
                point.y = Float::ZERO;
            }
            BlendAxes::One(x)
        }
        _ => BlendAxes::Two([x, first_number(machine, x)]),
    };
    AnimationMotion::Space(BlendSpace { axes, points })
}

/// A place no point of `space` is at.
fn free_place(space: &BlendSpace) -> Option<(Float, Float)> {
    let taken = |x: f64, y: f64| {
        let mut points = space.points.iter();
        points.any(|point| point.x.get() == x && point.y.get() == y)
    };
    let right = space.points.iter().map(|point| point.x.get());
    let right = right.reduce(f64::max).map_or(0.0, |held| held + 1.0);
    let flat = matches!(space.axes, BlendAxes::Two(_));
    let near = PLACES.into_iter().filter(|(x, y)| flat && !taken(*x, *y));
    let near = near.chain([(right, 0.0)]);
    let near: Vec<(Float, Float)> = near
        .filter_map(|(x, y)| Float::new(x).zip(Float::new(y)))
        .collect();
    // Of those, one that takes the points of a plane off their line.
    let covers = |(x, y): &(Float, Float)| {
        let mut with = space.clone();
        let clip = "".into();
        with.points.push(BlendPoint { clip, x: *x, y: *y });
        with.covers()
    };
    let found = near.iter().find(|place| covers(place));
    found.or_else(|| near.first()).copied()
}

const fn set(part: PartId, motion: AnimationMotion) -> AnimationEdit {
    AnimationEdit::SetMotion { part, motion }
}

/// The blend space of the chosen part after `change`.
fn spaced(chosen: Chosen<'_>, change: impl FnOnce(&mut BlendSpace)) -> Option<AnimationEdit> {
    let (part, motion) = played(chosen)?;
    let mut space = motion.space()?.clone();
    change(&mut space);
    Some(set(part, AnimationMotion::Space(space)))
}

/// The chosen layer as an edit, after `change`.
fn layered(chosen: Chosen<'_>, change: impl FnOnce(&mut AnimationLayer)) -> Option<AnimationEdit> {
    let Chosen::Layer(held) = chosen else {
        return None;
    };
    let mut held = held.clone();
    change(&mut held);
    Some(AnimationEdit::SetLayer {
        layer: held.id,
        name: held.name,
        additive: held.additive,
        weight: held.weight,
        tracks: held.tracks,
    })
}

/// The edit that a button or a list of a motion or a layer makes.
pub fn changed(
    message: &Msg,
    machine: &Animation,
    chosen: Chosen<'_>,
) -> Option<(&'static str, AnimationEdit)> {
    let edit = match *message {
        Msg::Plays(count) => {
            let (part, motion) = played(chosen)?;
            set(part, reshaped(machine, motion, count))
        }
        Msg::Axis(at, id) => spaced(chosen, |space| match &mut space.axes {
            BlendAxes::One(x) => *x = Some(id),
            BlendAxes::Two(both) => {
                if let Some(held) = both.get_mut(at) {
                    *held = Some(id);
                }
            }
        })?,
        Msg::AddPoint => {
            let space = played(chosen)?.1.space()?;
            let (x, y) = free_place(space)?;
            let clip = "".into();
            spaced(chosen, |space| space.points.push(BlendPoint { clip, x, y }))?
        }
        Msg::RemovePoint(at) => spaced(chosen, |space| {
            let at = usize::from(at);
            if at < space.points.len() {
                space.points.remove(at);
            }
        })?,
        Msg::Additive(additive) => layered(chosen, |held| held.additive = additive)?,
        Msg::Weighed(by) => {
            let weight = match by {
                Some(id) => LayerWeight::Parameter(id),
                None => LayerWeight::Fixed(Float::ONE),
            };
            layered(chosen, |held| held.weight = weight)?
        }
        _ => return None,
    };
    let status = if matches!(chosen, Chosen::Layer(_)) {
        "Layer changed"
    } else {
        "State changed"
    };
    Some((status, edit))
}

/// The edit that writes `text` in the field `part`, if it is one of these.
pub fn written(
    part: Typed,
    text: &str,
    machine: &Animation,
    chosen: Chosen<'_>,
) -> Result<Option<AnimationEdit>, &'static str> {
    let text = text.trim();
    let root = |change: fn(&mut RootMotion, &str)| {
        let mut root = machine.root.clone();
        change(&mut root, text);
        Some(AnimationEdit::SetRootMotion(root))
    };
    let point = |at: u8, change: &dyn Fn(&mut BlendPoint)| {
        spaced(chosen, |space| {
            if let Some(held) = space.points.get_mut(usize::from(at)) {
                change(held);
            }
        })
    };
    Ok(match part {
        Typed::Clip => {
            played(chosen).map(|(part, _)| set(part, AnimationMotion::Clip(text.into())))
        }
        Typed::PointClip(at) => point(at, &|held| held.clip = text.into()),
        Typed::PointX(at) => {
            let x = number(text)?;
            point(at, &|held| held.x = x)
        }
        Typed::PointY(at) => {
            let y = number(text)?;
            point(at, &|held| held.y = y)
        }
        Typed::LayerName => layered(chosen, |held| held.name = text.into()),
        Typed::Weight => {
            let weight = number(text).ok();
            let weight = weight.filter(|held| (0.0..=1.0).contains(&held.get()));
            let weight = LayerWeight::Fixed(weight.ok_or(NOT_A_WEIGHT)?);
            layered(chosen, |held| held.weight = weight)
        }
        Typed::Tracks => {
            let tracks = text.split(',').map(str::trim);
            let tracks = tracks.filter(|track| !track.is_empty());
            let tracks: Vec<Box<str>> = tracks.map(Box::from).collect();
            layered(chosen, |held| held.tracks = tracks)
        }
        Typed::RootTrack => root(|held, text| held.track = text.into()),
        Typed::RootPosition => root(|held, text| held.position = text.into()),
        Typed::RootRotation => root(|held, text| held.rotation = text.into()),
        Typed::MarkName(_) | Typed::NotifyTime(_) | Typed::CurveKeys(_) => {
            marks::written(part, text, machine)?
        }
        Typed::Player
        | Typed::StateName
        | Typed::Fade
        | Typed::Priority
        | Typed::ParameterName
        | Typed::ParameterStart
        | Typed::Against
        | Typed::TryValue(_) => None,
    })
}
