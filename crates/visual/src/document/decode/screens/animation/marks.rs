//! The records of the notifies and curves of a state machine.

use super::{FormatError, Line, Problem, number, part};
use crate::document::decode::{admit, reserve};
use crate::semantic::{
    Animation, AnimationCurve, AnimationNotify, CurveKey, MAX_ANIMATION_CURVES,
    MAX_ANIMATION_NOTIFIES, MAX_CURVE_KEYS,
};

pub(super) fn notify(line: &mut Line<'_>, held: &mut Animation) -> Result<(), FormatError> {
    admit(line, held.notifies.len(), MAX_ANIMATION_NOTIFIES)?;
    reserve(&mut held.notifies, line.number())?;
    held.notifies.push(AnimationNotify {
        id: part(line)?,
        part: part(line)?,
        time: number(line)?,
        name: line.text()?.into(),
        clip: line.text()?.into(),
    });
    Ok(())
}

pub(super) fn curve(line: &mut Line<'_>, held: &mut Animation) -> Result<(), FormatError> {
    admit(line, held.curves.len(), MAX_ANIMATION_CURVES)?;
    reserve(&mut held.curves, line.number())?;
    held.curves.push(AnimationCurve {
        id: part(line)?,
        part: part(line)?,
        name: line.text()?.into(),
        clip: line.text()?.into(),
        keys: Vec::new(),
    });
    Ok(())
}

pub(super) fn key(line: &mut Line<'_>, held: &mut Animation) -> Result<(), FormatError> {
    let id = part(line)?;
    let found = held.curves.iter_mut().find(|held| held.id == id);
    let curve = found.ok_or(line.fail(Problem::Malformed))?;
    admit(line, curve.keys.len(), MAX_CURVE_KEYS)?;
    reserve(&mut curve.keys, line.number())?;
    let (time, value) = (number(line)?, number(line)?);
    curve.keys.push(CurveKey { time, value });
    Ok(())
}
