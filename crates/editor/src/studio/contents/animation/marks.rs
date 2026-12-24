//! The notifies and curves of the chosen state or layer, as edits of the
//! machine.

use super::{Chosen, Msg, Typed, drafts::free, motion};
use crate::studio::contents::number;
use visual::semantic::{Animation, AnimationEdit, CurveKey, PartId};

const NOT_KEYS: &str = "Write the keys as time:value, separated by commas, such as 0:0, 0.5:1";

/// The clips that the chosen state or layer plays, each once.
pub fn clips(chosen: Chosen<'_>) -> Vec<&str> {
    let mut found: Vec<&str> = Vec::new();
    let clips = motion::played(chosen).into_iter();
    for clip in clips.flat_map(|(_, motion)| motion.clips()) {
        if !clip.is_empty() && !found.contains(&clip) {
            found.push(clip);
        }
    }
    found
}

/// The edit that a button or a list of a notify or curve makes.
pub fn changed(
    message: &Msg,
    machine: &Animation,
    chosen: Chosen<'_>,
) -> Option<(&'static str, AnimationEdit)> {
    let first = || {
        let part = motion::played(chosen)?.0;
        let clip: Box<str> = (*clips(chosen).first()?).into();
        Some((part, clip))
    };
    Some(match message {
        Msg::AddNotify => {
            let (part, clip) = first()?;
            let name = "notify".into();
            let edit = AnimationEdit::AddNotify { part, clip, name };
            ("Notify added", edit)
        }
        Msg::AddCurve => {
            let (part, clip) = first()?;
            let taken = machine.curves.iter().map(|held| &*held.name);
            let name = free("curve", taken);
            let edit = AnimationEdit::AddCurve { part, clip, name };
            ("Curve added", edit)
        }
        Msg::RemoveMark(id) => {
            let edit = if machine.notify(*id).is_some() {
                AnimationEdit::RemoveNotify(*id)
            } else {
                AnimationEdit::RemoveCurve(*id)
            };
            ("Deleted · Ctrl+Z restores it", edit)
        }
        Msg::MarkClip(id, clip) => ("Clip changed", moved(machine, *id, clip)?),
        _ => return None,
    })
}

/// The notify or curve `id` on the clip `clip`.
fn moved(machine: &Animation, id: PartId, clip: &str) -> Option<AnimationEdit> {
    let notified = machine.notify(id).map(|held| AnimationEdit::SetNotify {
        notify: id,
        clip: clip.into(),
        name: held.name.clone(),
        time: held.time,
    });
    notified.or_else(|| {
        let held = machine.curve(id)?;
        Some(AnimationEdit::SetCurve {
            curve: id,
            clip: clip.into(),
            name: held.name.clone(),
            keys: held.keys.clone(),
        })
    })
}

fn keys_text(keys: &[CurveKey]) -> String {
    let keys = keys.iter().map(|key| {
        let [time, value] = [key.time, key.value].map(|held| held.get().to_string());
        [time, value].join(":")
    });
    keys.collect::<Vec<_>>().join(", ")
}

fn keys(text: &str) -> Result<Vec<CurveKey>, &'static str> {
    let held = text.split(',').map(str::trim);
    let held = held.filter(|key| !key.is_empty());
    let read = held.map(|key| {
        let (time, value) = key.split_once(':').ok_or(NOT_KEYS)?;
        Ok(CurveKey {
            time: number(time)?,
            value: number(value)?,
        })
    });
    read.collect()
}

/// What the field of a notify or curve shows.
pub fn shown(part: Typed, machine: &Animation) -> String {
    let found = match part {
        Typed::MarkName(id) => {
            let notify = machine.notify(id).map(|held| &held.name);
            let name = notify.or_else(|| machine.curve(id).map(|held| &held.name));
            name.map(ToString::to_string)
        }
        Typed::NotifyTime(id) => machine.notify(id).map(|held| held.time.get().to_string()),
        Typed::CurveKeys(id) => machine.curve(id).map(|held| keys_text(&held.keys)),
        _ => None,
    };
    found.into_iter().collect()
}

/// The edit that writes `text` in the field `part`, if it is one of these.
pub fn written(
    part: Typed,
    text: &str,
    machine: &Animation,
) -> Result<Option<AnimationEdit>, &'static str> {
    let text = text.trim();
    Ok(match part {
        Typed::MarkName(id) => {
            let notified = machine.notify(id).map(|held| AnimationEdit::SetNotify {
                notify: id,
                clip: held.clip.clone(),
                name: text.into(),
                time: held.time,
            });
            notified.or_else(|| {
                let held = machine.curve(id)?;
                Some(AnimationEdit::SetCurve {
                    curve: id,
                    clip: held.clip.clone(),
                    name: text.into(),
                    keys: held.keys.clone(),
                })
            })
        }
        Typed::NotifyTime(id) => {
            let time = number(text)?;
            machine.notify(id).map(|held| AnimationEdit::SetNotify {
                notify: id,
                clip: held.clip.clone(),
                name: held.name.clone(),
                time,
            })
        }
        Typed::CurveKeys(id) => {
            let keys = keys(text)?;
            machine.curve(id).map(|held| AnimationEdit::SetCurve {
                curve: id,
                clip: held.clip.clone(),
                name: held.name.clone(),
                keys,
            })
        }
        _ => None,
    })
}
