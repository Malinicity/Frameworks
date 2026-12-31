//! The records of a widget and of an animation state machine. What they name
//! and do not hold is kept for the diagnostics to tell.

use super::super::{FormatError, Problem};
use super::lines::{Line, Lines};
use super::symbols::identity;
use super::{admit, reserve};
use crate::graph::{Float, SymbolId};
use crate::semantic::{
    Content, Edges, Extent, FocusMode, Held, MAX_WIDGET_ITEMS, MAX_WIDGET_NODES, Margins,
    MouseFilter, PartId, ScrollBar, SizeFlags, Sizing, Symbols, TextAlign, TextValign, TextureFile,
    ThemeFile, ValueRange, Widget, WidgetClass, WidgetNode, WidgetSide, WidgetSignal,
};

mod animation;

pub(super) use animation::animation;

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
    let mut given = 0u32;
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
    given: &mut u32,
) -> Result<(), FormatError> {
    let malformed = line.fail(Problem::Malformed);
    let mut once = |bit: u32| {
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
        "theme" => {
            once(11)?;
            let uid = line.text()?.into();
            let path = line.text()?.into();
            node.theme = Some(ThemeFile { uid, path });
        }
        "range" => {
            once(10)?;
            node.values = ValueRange {
                minimum: number(line)?,
                maximum: number(line)?,
                value: number(line)?,
            };
        }
        "clip" => {
            once(12)?;
            node.clip = true;
        }
        "tooltip" => {
            once(13)?;
            node.tooltip = line.text()?.into();
        }
        "mouse" => {
            once(14)?;
            node.mouse = Some(MouseFilter::of(line.word()?).ok_or(malformed)?);
        }
        "focus_mode" => {
            once(15)?;
            node.focus_mode = Some(FocusMode::of(line.word()?).ok_or(malformed)?);
        }
        "instance" => {
            once(16)?;
            node.widget = Some(SymbolId::new(line.parse()?));
        }
        "columns" => {
            once(17)?;
            node.settings.columns = line.parse()?;
        }
        "bars" => {
            once(18)?;
            let across = ScrollBar::of(line.word()?).ok_or(malformed)?;
            let down = ScrollBar::of(line.word()?).ok_or(malformed)?;
            node.settings.bars = (across, down);
        }
        "follow_focus" => {
            once(19)?;
            node.settings.follow_focus = true;
        }
        "step" => {
            once(20)?;
            node.settings.step = Some(number(line)?);
        }
        "margins" => {
            once(21)?;
            node.settings.margins = Margins {
                left: line.parse()?,
                top: line.parse()?,
                right: line.parse()?,
                bottom: line.parse()?,
            };
        }
        "item" => {
            admit(line, node.settings.items.len(), MAX_WIDGET_ITEMS)?;
            let text = line.text()?.into();
            reserve(&mut node.settings.items, line.number())?;
            node.settings.items.push(text);
        }
        "title" => {
            once(22)?;
            node.settings.title = line.text()?.into();
        }
        "placeholder" => {
            once(23)?;
            node.settings.placeholder = line.text()?.into();
        }
        "cell" => {
            once(24)?;
            node.settings.cell = Some(line.parse()?);
        }
        "pressed" => {
            once(25)?;
            node.settings.pressed = true;
        }
        "selected" => {
            once(26)?;
            node.settings.selected = line.parse()?;
        }
        "tab" => {
            once(27)?;
            node.settings.tab = Some(part(line)?);
        }
        "text_align" => {
            once(28)?;
            node.text_align = Some(TextAlign::of(line.word()?).ok_or(malformed)?);
        }
        "text_valign" => {
            once(29)?;
            node.text_valign = Some(TextValign::of(line.word()?).ok_or(malformed)?);
        }
        "follow" => {
            once(30)?;
            node.follow = Some(crate::semantic::Follow {
                offset: [number(line)?, number(line)?, number(line)?],
                pivot: [number(line)?, number(line)?],
            });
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
