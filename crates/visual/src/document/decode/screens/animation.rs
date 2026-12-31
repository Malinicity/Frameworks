//! The records of an animation state machine.

use super::{FormatError, Line, Lines, Problem, close, identity, number, part};
use crate::document::decode::{admit, reserve};
use crate::graph::{Float, SymbolId};
use crate::semantic::{
    Animation, AnimationCondition, AnimationLayer, AnimationMotion, AnimationParameter,
    AnimationState, AnimationTransition, BlendAxes, BlendAxis, BlendPoint, BlendSpace, BlendSync,
    Clock, Comparison, Content, Held, LayerWeight, MAX_ANIMATION_LAYERS, MAX_ANIMATION_PARAMETERS,
    MAX_ANIMATION_STATES, MAX_ANIMATION_TRANSITIONS, MAX_BLEND_POINTS, MAX_FILTER_TRACKS,
    ParameterValue, PartId, RootMotion, StateAlias, Symbols,
};

mod marks;

pub(in crate::document::decode) fn animation(
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
) -> Result<(), FormatError> {
    let id = identity(&mut head)?;
    let name = head.text()?.into_boxed_str();
    let entry = PartId(head.assignment("entry=")?);
    head.finish()?;
    let mut held = Animation {
        states: Vec::new(),
        transitions: Vec::new(),
        parameters: Vec::new(),
        layers: Vec::new(),
        notifies: Vec::new(),
        curves: Vec::new(),
        root: RootMotion::default(),
        clock: Clock::Idle,
        speed_parameter: None,
        entry,
        class: None,
        player: "".into(),
        issued: 0,
    };
    loop {
        let mut line = lines.required()?;
        match line.word()? {
            "ids" => {
                held.issued = line.parse()?;
                line.finish()?;
                break;
            }
            "class" if held.class.is_none() => {
                held.class = Some(SymbolId::new(line.parse()?));
            }
            "player" if held.player.is_empty() => {
                held.player = line.text()?.into();
            }
            "root" if held.root == RootMotion::default() => {
                held.root = RootMotion {
                    track: line.text()?.into(),
                    position: line.text()?.into(),
                    rotation: line.text()?.into(),
                };
            }
            "clock" if held.clock == Clock::Idle => match line.word()? {
                "physics" => held.clock = Clock::Physics,
                _ => return Err(line.fail(Problem::Malformed)),
            },
            "pace" if held.speed_parameter.is_none() => {
                held.speed_parameter = Some(part(&mut line)?);
            }
            "state" => {
                admit(&line, held.states.len(), MAX_ANIMATION_STATES)?;
                reserve(&mut held.states, line.number())?;
                let id = part(&mut line)?;
                let name = line.text()?.into();
                let motion = AnimationMotion::Clip(line.text()?.into());
                held.states.push(AnimationState::new(id, name, motion));
            }
            "speed" => speed(&mut line, &mut held)?,
            "optional" => optional(&mut line, &mut held)?,
            word @ ("parameter" | "number") => {
                admit(&line, held.parameters.len(), MAX_ANIMATION_PARAMETERS)?;
                reserve(&mut held.parameters, line.number())?;
                let id = part(&mut line)?;
                let start = if word == "number" {
                    ParameterValue::Number(number(&mut line)?)
                } else {
                    ParameterValue::Flag(line.parse()?)
                };
                held.parameters.push(AnimationParameter {
                    id,
                    start,
                    name: line.text()?.into(),
                });
            }
            "layer" => {
                admit(&line, held.layers.len(), MAX_ANIMATION_LAYERS)?;
                reserve(&mut held.layers, line.number())?;
                held.layers.push(layer(&mut line)?);
            }
            "space" => space(&mut line, &mut held)?,
            "point" => point(&mut line, &mut held)?,
            "bound" => bound(&mut line, &mut held)?,
            "track" => track(&mut line, &mut held)?,
            "branch" => branch(&mut line, &mut held)?,
            "synced" => layer_of(&mut line, &mut held)?.sync = true,
            "axis" => axis_grid(&mut line, &mut held)?,
            "sync" => sync(&mut line, &mut held)?,
            "alias" => alias(&mut line, &mut held)?,
            "member" => member(&mut line, &mut held)?,
            "notify" => marks::notify(&mut line, &mut held)?,
            "curve" => marks::curve(&mut line, &mut held)?,
            "key" => marks::key(&mut line, &mut held)?,
            "transition" => {
                admit(&line, held.transitions.len(), MAX_ANIMATION_TRANSITIONS)?;
                reserve(&mut held.transitions, line.number())?;
                held.transitions.push(transition(&mut line)?);
            }
            _ => return Err(line.fail(Problem::Malformed)),
        }
        line.finish()?;
    }
    close(lines, "animation")?;
    reserve(&mut symbols.contents, lines.number())?;
    let what = Held::Animation(held);
    symbols.contents.push(Content { id, name, what });
    Ok(())
}

fn layer(line: &mut Line<'_>) -> Result<AnimationLayer, FormatError> {
    let id = part(line)?;
    let name = line.text()?.into();
    let additive = match line.word()? {
        "replace" => false,
        "add" => true,
        _ => return Err(line.fail(Problem::Malformed)),
    };
    let weight = line.word()?;
    let weight = if let Some(held) = weight.strip_prefix("fixed=") {
        let held = held.parse().ok().and_then(Float::new);
        LayerWeight::Fixed(held.ok_or(line.fail(Problem::Malformed))?)
    } else {
        let held = weight.strip_prefix("by=");
        let held = held.and_then(|held| held.parse().ok());
        LayerWeight::Parameter(PartId(held.ok_or(line.fail(Problem::Malformed))?))
    };
    Ok(AnimationLayer {
        id,
        name,
        motion: AnimationMotion::Clip(line.text()?.into()),
        additive,
        weight,
        tracks: Vec::new(),
        branches: Vec::new(),
        sync: false,
    })
}

/// The motion of the state or layer that the next word of `line` names.
fn motion_of<'a>(
    line: &mut Line<'_>,
    held: &'a mut Animation,
) -> Result<&'a mut AnimationMotion, FormatError> {
    let id = part(line)?;
    let states = held.states.iter_mut();
    let states = states.map(|held| (held.id, &mut held.motion));
    let layers = held.layers.iter_mut();
    let layers = layers.map(|held| (held.id, &mut held.motion));
    let mut found = states.chain(layers).filter(|(held, _)| *held == id);
    let found = found.next().map(|(_, motion)| motion);
    found.ok_or(line.fail(Problem::Malformed))
}

/// Zero is an axis that has no parameter yet.
fn axis(line: &mut Line<'_>) -> Result<Option<PartId>, FormatError> {
    let id: u32 = line.parse()?;
    Ok((id != 0).then_some(PartId(id)))
}

fn space(line: &mut Line<'_>, held: &mut Animation) -> Result<(), FormatError> {
    let motion = motion_of(line, held)?;
    if !matches!(motion, AnimationMotion::Clip(clip) if clip.is_empty()) {
        return Err(line.fail(Problem::Malformed));
    }
    let axes = match line.word()? {
        "1" => BlendAxes::One(axis(line)?),
        "2" => BlendAxes::Two([axis(line)?, axis(line)?]),
        _ => return Err(line.fail(Problem::Malformed)),
    };
    *motion = AnimationMotion::Space(BlendSpace::new(axes, Vec::new()));
    Ok(())
}

/// The blend space of the state or layer that the next word of `line` names.
fn space_of<'a>(
    line: &mut Line<'_>,
    held: &'a mut Animation,
) -> Result<&'a mut BlendSpace, FormatError> {
    let number = line.number();
    match motion_of(line, held)? {
        AnimationMotion::Space(space) => Ok(space),
        _ => Err(FormatError::new(number, Problem::Malformed)),
    }
}

fn axis_grid(line: &mut Line<'_>, held: &mut Animation) -> Result<(), FormatError> {
    let space = space_of(line, held)?;
    let at: usize = line.parse()?;
    let axis = BlendAxis {
        low: number(line)?,
        high: number(line)?,
        divisions: line.parse()?,
        snap: line.parse()?,
        smoothing: number(line)?,
    };
    let kept = space.axis.get_mut(at);
    *kept.ok_or(line.fail(Problem::Malformed))? = axis;
    Ok(())
}

fn sync(line: &mut Line<'_>, held: &mut Animation) -> Result<(), FormatError> {
    let space = space_of(line, held)?;
    space.sync = match line.word()? {
        "independent" => BlendSync::Independent,
        "cyclic" => BlendSync::Cyclic,
        _ => return Err(line.fail(Problem::Malformed)),
    };
    Ok(())
}

fn point(line: &mut Line<'_>, held: &mut Animation) -> Result<(), FormatError> {
    let AnimationMotion::Space(space) = motion_of(line, held)? else {
        return Err(line.fail(Problem::Malformed));
    };
    admit(line, space.points.len(), MAX_BLEND_POINTS)?;
    reserve(&mut space.points, line.number())?;
    let (x, y) = (number(line)?, number(line)?);
    let clip = line.text()?.into();
    let bound = [None; 2];
    space.points.push(BlendPoint { clip, x, y, bound });
    Ok(())
}

/// The parameters that place one point already read, by its place among them.
fn bound(line: &mut Line<'_>, held: &mut Animation) -> Result<(), FormatError> {
    let space = space_of(line, held)?;
    let at: usize = line.parse()?;
    let bound = [axis(line)?, axis(line)?];
    let found = space.points.get_mut(at);
    let found = found.filter(|held| held.bound == [None; 2] && bound != [None; 2]);
    found.ok_or(line.fail(Problem::Malformed))?.bound = bound;
    Ok(())
}

/// The layer that the next word of `line` names.
fn layer_of<'a>(
    line: &mut Line<'_>,
    held: &'a mut Animation,
) -> Result<&'a mut AnimationLayer, FormatError> {
    let id = part(line)?;
    let found = held.layers.iter_mut().find(|held| held.id == id);
    found.ok_or(line.fail(Problem::Malformed))
}

fn branch(line: &mut Line<'_>, held: &mut Animation) -> Result<(), FormatError> {
    let layer = layer_of(line, held)?;
    admit(line, layer.branches.len(), MAX_FILTER_TRACKS)?;
    reserve(&mut layer.branches, line.number())?;
    layer.branches.push(line.text()?.into());
    Ok(())
}

fn track(line: &mut Line<'_>, held: &mut Animation) -> Result<(), FormatError> {
    let layer = layer_of(line, held)?;
    admit(line, layer.tracks.len(), MAX_FILTER_TRACKS)?;
    reserve(&mut layer.tracks, line.number())?;
    layer.tracks.push(line.text()?.into());
    Ok(())
}

/// `at-end`, `when=N` or `unless=N` for a flag, or `compare=N <operator> <value>`.
fn condition(line: &mut Line<'_>) -> Result<AnimationCondition, FormatError> {
    let waits = line.word()?;
    if waits == "at-end" {
        return Ok(AnimationCondition::AtEnd);
    }
    let named = |key| {
        let number = waits.strip_prefix(key);
        let number = number.and_then(|number| number.parse().ok());
        number.map(PartId)
    };
    if let Some(flag) = named("when=") {
        return Ok(AnimationCondition::Parameter(flag));
    }
    if let Some(flag) = named("unless=") {
        return Ok(AnimationCondition::Not(flag));
    }
    let parameter = named("compare=").ok_or(line.fail(Problem::Malformed))?;
    let operator = line.word()?;
    let mut held = Comparison::ALL.into_iter();
    let comparison = held.find(|held| held.operator() == operator);
    Ok(AnimationCondition::Compare {
        parameter,
        comparison: comparison.ok_or(line.fail(Problem::Malformed))?,
        against: number(line)?,
    })
}

/// The speed of the state the next word of `line` names, and the parameter that
/// multiplies it, zero for none. It is said once, and only when the state says
/// how fast it plays.
fn speed(line: &mut Line<'_>, held: &mut Animation) -> Result<(), FormatError> {
    let id = part(line)?;
    let found = held.states.iter_mut().find(|held| held.id == id);
    let state = found.ok_or(line.fail(Problem::Malformed))?;
    if state.is_paced() {
        return Err(line.fail(Problem::Malformed));
    }
    state.speed = number(line)?;
    let by: u32 = line.parse()?;
    state.speed_parameter = (by != 0).then_some(PartId(by));
    if !state.is_paced() {
        return Err(line.fail(Problem::Malformed));
    }
    Ok(())
}

/// The state the next word of `line` names is one an instance may lack.
fn optional(line: &mut Line<'_>, held: &mut Animation) -> Result<(), FormatError> {
    let id = part(line)?;
    let found = held.states.iter_mut().find(|held| held.id == id);
    let state = found.ok_or(line.fail(Problem::Malformed))?;
    if state.optional {
        return Err(line.fail(Problem::Malformed));
    }
    state.optional = true;
    Ok(())
}

/// Make the state the next word of `line` names an alias.
fn alias(line: &mut Line<'_>, held: &mut Animation) -> Result<(), FormatError> {
    let motion = motion_of(line, held)?;
    if !matches!(motion, AnimationMotion::Clip(clip) if clip.is_empty()) {
        return Err(line.fail(Problem::Malformed));
    }
    let stands = match line.word()? {
        "every" => StateAlias::Every,
        "of" => StateAlias::Of(Vec::new()),
        _ => return Err(line.fail(Problem::Malformed)),
    };
    *motion = AnimationMotion::Alias(stands);
    Ok(())
}

fn member(line: &mut Line<'_>, held: &mut Animation) -> Result<(), FormatError> {
    let AnimationMotion::Alias(StateAlias::Of(states)) = motion_of(line, held)? else {
        return Err(line.fail(Problem::Malformed));
    };
    admit(line, states.len(), MAX_ANIMATION_STATES)?;
    reserve(states, line.number())?;
    states.push(part(line)?);
    Ok(())
}

fn transition(line: &mut Line<'_>) -> Result<AnimationTransition, FormatError> {
    let id = part(line)?;
    let from = part(line)?;
    let to = part(line)?;
    let fade: f64 = line.assignment("fade=")?;
    let fade = Float::new(fade).ok_or(line.fail(Problem::Malformed))?;
    let priority = line.assignment("priority=")?;
    // Each thing it waits for, to the end of the line.
    let mut when = Vec::new();
    loop {
        reserve(&mut when, line.number())?;
        when.push(condition(line)?);
        if line.is_done() {
            break;
        }
    }
    Ok(AnimationTransition {
        id,
        from,
        to,
        fade,
        priority,
        when,
    })
}
