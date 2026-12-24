//! The records of a widget and of an animation state machine. What they name
//! and do not hold is kept for the diagnostics to tell.

use super::super::{FormatError, Problem};
use super::lines::{Line, Lines};
use super::symbols::identity;
use super::{admit, reserve};
use crate::graph::{Float, SymbolId};
use crate::semantic::{
    Animation, AnimationCondition, AnimationParameter, AnimationState, AnimationTransition,
    Content, Edges, Extent, Held, MAX_ANIMATION_PARAMETERS, MAX_ANIMATION_STATES,
    MAX_ANIMATION_TRANSITIONS, MAX_WIDGET_NODES, PartId, SizeFlags, Sizing, Symbols, TextureFile,
    ValueRange, Widget, WidgetClass, WidgetNode, WidgetSide, WidgetSignal,
};

pub(super) fn widget(
    mut head: Line<'_>,
    lines: &mut Lines<'_>,
    symbols: &mut Symbols,
) -> Result<(), FormatError> {
    let id = identity(&mut head)?;
    let name = head.text()?.into_boxed_str();
    head.finish()?;
    let mut held = Widget {
        nodes: Vec::new(),
        issued: 0,
    };
    // Which properties the last control was given.
    let mut given = 0u16;
    loop {
        let mut line = lines.required()?;
        match line.word()? {
            "ids" => {
                held.issued = line.parse()?;
                line.finish()?;
                break;
            }
            "node" => {
                admit(&line, held.nodes.len(), MAX_WIDGET_NODES)?;
                let node = control(&mut line)?;
                reserve(&mut held.nodes, line.number())?;
                held.nodes.push(node);
                given = 0;
            }
            word => {
                let misplaced = line.fail(Problem::Malformed);
                let node = held.nodes.last_mut().ok_or(misplaced)?;
                property(word, &mut line, node, &mut given)?;
            }
        }
        line.finish()?;
    }
    close(lines, "widget")?;
    reserve(&mut symbols.contents, lines.number())?;
    let what = Held::Widget(held);
    symbols.contents.push(Content { id, name, what });
    Ok(())
}

fn close(lines: &mut Lines<'_>, record: &str) -> Result<(), FormatError> {
    let mut line = lines.required()?;
    line.keyword("end")?;
    line.keyword(record)?;
    line.finish()
}

fn part(line: &mut Line<'_>) -> Result<PartId, FormatError> {
    Ok(PartId(line.parse()?))
}

fn number(line: &mut Line<'_>) -> Result<Float, FormatError> {
    let held = line.parse()?;
    Float::new(held).ok_or(line.fail(Problem::Malformed))
}

fn control(line: &mut Line<'_>) -> Result<WidgetNode, FormatError> {
    let id = part(line)?;
    let place = line.word()?;
    let parent = if place == "root" {
        None
    } else {
        let number = place.strip_prefix("under=");
        let number = number.and_then(|number| number.parse().ok());
        Some(PartId(number.ok_or(line.fail(Problem::Malformed))?))
    };
    let class = WidgetClass::of(line.word()?).ok_or(line.fail(Problem::UnknownName))?;
    let name = line.text()?.into();
    Ok(WidgetNode::new(id, parent, class, name))
}

fn edges(line: &mut Line<'_>) -> Result<Edges, FormatError> {
    Ok(Edges {
        left: number(line)?,
        top: number(line)?,
        right: number(line)?,
        bottom: number(line)?,
    })
}

fn flags(line: &mut Line<'_>) -> Result<SizeFlags, FormatError> {
    let sizing = Sizing::of(line.word()?).ok_or(line.fail(Problem::Malformed))?;
    let expand = !line.is_done();
    if expand {
        line.keyword("expand")?;
    }
    Ok(SizeFlags { sizing, expand })
}

/// One line of what the last control holds, which it says once.
fn property(
    word: &str,
    line: &mut Line<'_>,
    node: &mut WidgetNode,
    given: &mut u16,
) -> Result<(), FormatError> {
    let malformed = line.fail(Problem::Malformed);
    let mut once = |bit: u16| {
        let fresh = *given & (1 << bit) == 0;
        *given |= 1 << bit;
        fresh.then_some(()).ok_or(malformed)
    };
    match word {
        "anchors" => {
            once(0)?;
            node.anchors = edges(line)?;
        }
        "offsets" => {
            once(1)?;
            node.offsets = edges(line)?;
        }
        "horizontal" => {
            once(2)?;
            node.horizontal = flags(line)?;
        }
        "vertical" => {
            once(3)?;
            node.vertical = flags(line)?;
        }
        "minimum" => {
            once(4)?;
            node.minimum = Extent {
                width: number(line)?,
                height: number(line)?,
            };
        }
        "text" => {
            once(5)?;
            node.text = line.text()?.into();
        }
        "hidden" => {
            once(6)?;
            node.visible = false;
        }
        "variation" => {
            once(7)?;
            node.variation = line.text()?.into();
        }
        "toggle" => {
            once(8)?;
            node.toggle = true;
        }
        "texture" => {
            once(9)?;
            let uid = line.text()?.into();
            let path = line.text()?.into();
            node.texture = Some(TextureFile { uid, path });
        }
        "range" => {
            once(10)?;
            node.values = ValueRange {
                minimum: number(line)?,
                maximum: number(line)?,
                value: number(line)?,
            };
        }
        "focus" => {
            let side = WidgetSide::of(line.word()?).ok_or(malformed)?;
            if node.focus.get(side).is_some() {
                return Err(malformed);
            }
            *node.focus.slot(side) = Some(part(line)?);
        }
        "on" => {
            let signal = WidgetSignal::of(line.word()?).ok_or(line.fail(Problem::UnknownName))?;
            let function = SymbolId::new(line.parse()?);
            if node.handlers.insert(signal, function).is_some() {
                return Err(malformed);
            }
        }
        _ => return Err(malformed),
    }
    Ok(())
}

pub(super) fn animation(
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
            "state" => {
                admit(&line, held.states.len(), MAX_ANIMATION_STATES)?;
                reserve(&mut held.states, line.number())?;
                held.states.push(AnimationState {
                    id: part(&mut line)?,
                    name: line.text()?.into(),
                    clip: line.text()?.into(),
                });
            }
            "parameter" => {
                admit(&line, held.parameters.len(), MAX_ANIMATION_PARAMETERS)?;
                reserve(&mut held.parameters, line.number())?;
                held.parameters.push(AnimationParameter {
                    id: part(&mut line)?,
                    start: line.parse()?,
                    name: line.text()?.into(),
                });
            }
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

fn transition(line: &mut Line<'_>) -> Result<AnimationTransition, FormatError> {
    let id = part(line)?;
    let from = part(line)?;
    let to = part(line)?;
    let fade: f64 = line.assignment("fade=")?;
    let fade = Float::new(fade).ok_or(line.fail(Problem::Malformed))?;
    let priority = line.assignment("priority=")?;
    let waits = line.word()?;
    let condition = if waits == "at-end" {
        AnimationCondition::AtEnd
    } else {
        let number = waits.strip_prefix("when=");
        let number = number.and_then(|number| number.parse().ok());
        AnimationCondition::Parameter(PartId(number.ok_or(line.fail(Problem::Malformed))?))
    };
    Ok(AnimationTransition {
        id,
        from,
        to,
        fade,
        priority,
        condition,
    })
}
