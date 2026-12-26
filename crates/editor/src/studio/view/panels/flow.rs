//! What the author decides about a node that chooses where execution goes.

use super::inspector::{field, wide};
use crate::studio::Message;
use crate::studio::declare::Act;
use crate::studio::view::chip;
use crate::theme;
use iced::widget::{checkbox, column, row, space, text};
use iced::{Element, Fill, alignment};
use visual::graph::{Builtin, DataType, Flow, Kind, Several};

/// The width of each of the two steps of a count.
const STEP: u32 = 32;

fn recast(flow: Flow) -> Message {
    Message::Declare(Act::Recast(Kind::Flow(flow)))
}

/// How many of something a node has, with a step down and one up.
fn counted<'a>(
    name: &'static str,
    count: u8,
    turned: impl Fn(u8) -> Option<Message>,
) -> Element<'a, Message> {
    let steps = row![
        chip("−", count.checked_sub(1).and_then(&turned), false).width(STEP),
        text(count)
            .size(12)
            .color(theme::colors().text)
            .width(Fill)
            .center(),
        chip("+", count.checked_add(1).and_then(&turned), false).width(STEP),
    ];
    let steps = steps.spacing(6).align_y(alignment::Vertical::Center);
    field(name, steps)
}

fn inputs<'a>(several: Several) -> Element<'a, Message> {
    let turned = |count| {
        let held = several.counting(count)?;
        Some(Message::Declare(Act::Recast(Kind::Several(held))))
    };
    counted("Inputs", several.count(), turned)
}

/// The number of outputs, the type a switch compares and how a gate starts,
/// for the nodes that have them.
pub(super) fn shape<'a>(kind: Kind) -> Element<'a, Message> {
    let flow = match kind {
        Kind::Flow(flow) => flow,
        Kind::Several(several) => return inputs(several),
        _ => return space::vertical().height(0).into(),
    };
    let mut fields = column![].spacing(10);
    if let Some(count) = flow.count() {
        let turned = |count| Some(recast(flow.counting(count)?));
        fields = fields.push(counted("Outputs", count, turned));
    }
    if let Flow::Match(ty, count) = flow {
        let types = [
            ("Integer", DataType::Integer),
            ("Text", DataType::Text),
            ("StringName", DataType::Builtin(Builtin::StringName)),
        ];
        // The three do not fit side by side, and two over one is not even.
        let mut choices = column![].spacing(2);
        for (name, of) in types {
            let wanted = (of != ty).then(|| recast(Flow::Match(of, count)));
            choices = choices.push(wide(chip(name, wanted, of == ty)));
        }
        fields = fields.push(field("Type", choices));
    }
    let starts = match flow {
        Flow::Gate(open) => Some(("Starts open", open, Flow::Gate(!open))),
        Flow::Once(closed) => Some(("Starts closed", closed, Flow::Once(!closed))),
        _ => None,
    };
    if let Some((name, held, turned)) = starts {
        let toggle = checkbox(held).on_toggle(move |_| recast(turned)).size(14);
        let toggle = crate::access::check(name, held, Some(recast(turned)), toggle);
        fields = fields.push(field(name, toggle));
    }
    fields.into()
}
