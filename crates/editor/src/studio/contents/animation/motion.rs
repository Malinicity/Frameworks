//! What the chosen state or layer plays, the other fields of a layer and the
//! root motion, as edits of the machine.

use super::{Chosen, Msg, Typed, marks};
use crate::studio::contents::number;
use visual::graph::Float;
use visual::semantic::{
    Animation, AnimationEdit, AnimationLayer, AnimationMotion, BlendAxes, BlendAxis, BlendPoint,
    BlendSpace, LayerWeight, MAX_BLEND_POINTS, ParameterValue, PartId, RootMotion,
};

const NOT_A_WEIGHT: &str = "Write a weight from 0 to 1";
const NOT_DIVISIONS: &str = "Write a whole number of divisions";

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
    let axis = |at: u8| space.and_then(|space| space.axis.get(usize::from(at)));
    if let (Typed::Branches, Chosen::Layer(held)) = (part, chosen) {
        return held.branches.join(", ");
    }
    let found = match (part, motion) {
        (Typed::AxisLow(at), _) => axis(at).map(|held| held.low.get().to_string()),
        (Typed::AxisHigh(at), _) => axis(at).map(|held| held.high.get().to_string()),
        (Typed::AxisDivisions(at), _) => axis(at).map(|held| held.divisions.to_string()),
        (Typed::AxisSmoothing(at), _) => axis(at).map(|held| held.smoothing.get().to_string()),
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
    // What another form of a space was told about its axes and clips stays.
    let kept = motion.space().map(|space| (space.axis, space.sync));
    let (x, mut points) = match motion {
        AnimationMotion::Clip(clip) => {
            let point = BlendPoint {
                clip: clip.clone(),
                x: Float::ZERO,
                y: Float::ZERO,
                bound: [None; 2],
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
                point.bound[1] = None;
            }
            BlendAxes::One(x)
        }
        _ => BlendAxes::Two([x, first_number(machine, x)]),
    };
    let mut space = BlendSpace::new(axes, points);
    if let Some((axis, sync)) = kept {
        space.axis = axis;
        space.sync = sync;
    }
    AnimationMotion::Space(space)
}

/// A place no point of `space` is at.
fn free_place(space: &BlendSpace) -> Option<(Float, Float)> {
    let taken = |(x, y): &(Float, Float)| {
        let mut points = space.points.iter();
        points.any(|point| point.x.get() == x.get() && point.y.get() == y.get())
    };
    let right = space.points.iter().map(|point| point.x.get());
    let right = right.reduce(f64::max).map_or(0.0, |held| held + 1.0);
    let flat = matches!(space.axes, BlendAxes::Two(_));
    let near = PLACES.into_iter().filter(|_| flat);
    let near = near.chain([(right, 0.0)]);
    let near = near.filter_map(|(x, y)| Float::new(x).zip(Float::new(y)));
    // On a grid that snaps they land on its lines, and its crossings are tried.
    let [first, second] = space.axis;
    let near = near.map(|(x, y)| (first.snapped(x), if flat { second.snapped(y) } else { y }));
    let crossings = crossings(first, second.snap && flat, second);
    let free = near.chain(crossings).filter(|place| !taken(place));
    // More of them than a space has points always holds a free one.
    let near: Vec<(Float, Float)> = free.take(2 * MAX_BLEND_POINTS).collect();
    // Of those, one that takes the points of a plane off their line.
    let covers = |(x, y): &(Float, Float)| {
        let mut with = space.clone();
        let clip = "".into();
        let bound = [None; 2];
        with.points.push(BlendPoint {
            clip,
            x: *x,
            y: *y,
            bound,
        });
        with.covers()
    };
    let found = near.iter().find(|place| covers(place));
    found.or_else(|| near.first()).copied()
}

/// The crossings of the grid of the first axis while it snaps, with those of the
/// second when `up`.
fn crossings(
    first: BlendAxis,
    up: bool,
    second: BlendAxis,
) -> impl Iterator<Item = (Float, Float)> {
    let line = |axis: BlendAxis, at: u16| {
        let step = (axis.high.get() - axis.low.get()) / f64::from(axis.divisions);
        Float::new(axis.low.get() + f64::from(at) * step)
    };
    let across = first.snap.then_some(0..=first.divisions);
    across.into_iter().flatten().flat_map(move |x| {
        let rows = 0..=if up { second.divisions } else { 0 };
        rows.filter_map(move |y| {
            let y = if up {
                line(second, y)
            } else {
                Some(Float::ZERO)
            };
            line(first, x).zip(y)
        })
    })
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

/// Whether the chosen layer keeps time and the branches it touches, after
/// `change`.
fn tuned(
    chosen: Chosen<'_>,
    change: impl FnOnce(&mut bool, &mut Vec<Box<str>>),
) -> Option<AnimationEdit> {
    let Chosen::Layer(held) = chosen else {
        return None;
    };
    let (mut sync, mut branches) = (held.sync, held.branches.clone());
    change(&mut sync, &mut branches);
    Some(AnimationEdit::TuneLayer {
        layer: held.id,
        sync,
        branches,
    })
}

/// The names written in `text`, separated by commas.
fn listed(text: &str) -> Vec<Box<str>> {
    let names = text.split(',').map(str::trim);
    let names = names.filter(|name| !name.is_empty());
    names.map(Box::from).collect()
}

/// The edit that a button or a list of a motion or a layer makes.
pub fn changed(
    message: &Msg,
    machine: &Animation,
    chosen: Chosen<'_>,
) -> Option<(&'static str, AnimationEdit)> {
    let edit = match *message {
        Msg::Clock(clock) => return Some(("Step changed", AnimationEdit::SetClock(clock))),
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
            let bound = [None; 2];
            spaced(chosen, |space| {
                space.points.push(BlendPoint { clip, x, y, bound })
            })?
        }
        Msg::RemovePoint(at) => spaced(chosen, |space| {
            let at = usize::from(at);
            if at < space.points.len() {
                space.points.remove(at);
            }
        })?,
        Msg::Snap(at, snap) => spaced(chosen, |space| {
            if let Some(axis) = space.axis.get_mut(at) {
                axis.snap = snap;
            }
        })?,
        Msg::Sync(sync) => spaced(chosen, |space| space.sync = sync)?,
        Msg::LayerSynced(synced) => tuned(chosen, |sync, _| *sync = synced)?,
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
    let axis = |at: u8, change: &dyn Fn(&mut BlendAxis)| {
        spaced(chosen, |space| {
            if let Some(held) = space.axis.get_mut(usize::from(at)) {
                change(held);
            }
        })
    };
    let snapped = |at: usize, value: Float| {
        let space = played(chosen).and_then(|(_, motion)| motion.space());
        let held = space.and_then(|space| space.axis.get(at));
        held.map_or(value, |held| held.snapped(value))
    };
    Ok(match part {
        Typed::Clip => {
            played(chosen).map(|(part, _)| set(part, AnimationMotion::Clip(text.into())))
        }
        Typed::PointClip(at) => point(at, &|held| held.clip = text.into()),
        Typed::PointX(at) => {
            let x = snapped(0, number(text)?);
            point(at, &|held| held.x = x)
        }
        Typed::PointY(at) => {
            let y = snapped(1, number(text)?);
            point(at, &|held| held.y = y)
        }
        Typed::AxisLow(at) => {
            let low = number(text)?;
            axis(at, &|held| held.low = low)
        }
        Typed::AxisHigh(at) => {
            let high = number(text)?;
            axis(at, &|held| held.high = high)
        }
        Typed::AxisDivisions(at) => {
            let divisions = text.parse().map_err(|_| NOT_DIVISIONS)?;
            axis(at, &|held| held.divisions = divisions)
        }
        Typed::AxisSmoothing(at) => {
            let smoothing = number(text)?;
            axis(at, &|held| held.smoothing = smoothing)
        }
        Typed::Branches => tuned(chosen, |_, branches| *branches = listed(text)),
        Typed::LayerName => layered(chosen, |held| held.name = text.into()),
        Typed::Weight => {
            let weight = number(text).ok();
            let weight = weight.filter(|held| (0.0..=1.0).contains(&held.get()));
            let weight = LayerWeight::Fixed(weight.ok_or(NOT_A_WEIGHT)?);
            layered(chosen, |held| held.weight = weight)
        }
        Typed::Tracks => layered(chosen, |held| held.tracks = listed(text)),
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
        | Typed::Speed
        | Typed::Against(_)
        | Typed::TryValue(_) => None,
    })
}
