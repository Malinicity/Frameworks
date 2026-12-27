//! The preview of a state machine: the values given to its parameters, the
//! state it is in and the transition the last step took.

use super::super::choices::{Offer, muted, offers, toggle};
use super::say;
use crate::studio::contents::{
    MachineMsg, MachinePreview, MachineTry, MachineTyped, machine_state, machine_when,
};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use crate::uniform::uniform;
use iced::Element;
use iced::widget::{column, container, row, text};
use visual::semantic::{Animation, ParameterValue};

const HOW: &str = "Give the parameters values and step the rules the game goes by. A step takes one transition. No pose or sprite is drawn: the clips are in your scene's AnimationPlayer and the editor holds only their names. Crossfades and clip lengths are not timed: say when the clip has ended.";

fn try_it(what: MachineTry) -> Message {
    say(MachineMsg::Try(what))
}

/// What the last step did.
fn last(machine: &Animation, preview: &MachinePreview) -> String {
    let Some(taken) = preview.taken else {
        return String::from("Not stepped yet.");
    };
    let Some(taken) = taken else {
        return String::from("Nothing was ready: the machine stays.");
    };
    let Some(held) = machine.transition(taken) else {
        return String::from("The transition taken was deleted.");
    };
    let from = machine_state(machine, held.from);
    let to = machine_state(machine, held.to);
    let when = machine_when(machine, held.condition);
    ["Taken: ", from, " → ", to, "  · ", &when].concat()
}

impl Studio {
    pub(super) fn preview_view<'a>(
        &'a self,
        machine: &'a Animation,
        preview: &'a MachinePreview,
    ) -> Element<'a, Message> {
        let active = machine_state(machine, preview.active(machine));
        let mut shown = column![
            text("Preview").size(12),
            muted(HOW),
            text(["Active state: ", active].concat()).size(12),
            text(last(machine, preview)).size(11),
        ]
        .spacing(6)
        .padding([4, 10]);
        let mut flags = Vec::new();
        for parameter in &machine.parameters {
            match preview.value(machine, parameter.id) {
                Some(ParameterValue::Flag(value)) => {
                    let is = if value { " is true" } else { " is false" };
                    flags.push(Offer {
                        name: [&parameter.name, is].concat(),
                        chosen: value,
                        take: try_it(MachineTry::Flag(parameter.id, !value)),
                    });
                }
                Some(ParameterValue::Number(_)) => {
                    let words = ("Value, then Enter", "Value in the preview");
                    let part = MachineTyped::TryValue(parameter.id);
                    // Names of one width, so the fields start at one place.
                    let line = row![
                        container(muted(&*parameter.name)).width(130),
                        self.part_input(machine, words, part, 130),
                    ]
                    .align_y(iced::alignment::Vertical::Bottom);
                    shown = shown.push(line.spacing(8));
                }
                None => {}
            }
        }
        if !flags.is_empty() {
            shown = shown.push(offers(flags));
        }
        let ended = toggle("The clip has ended", preview.ended, |ended| {
            try_it(MachineTry::Ended(ended))
        });
        let steps = uniform([
            action("Step", Some(try_it(MachineTry::Step))),
            action("Start over", Some(try_it(MachineTry::Restart))),
        ]);
        shown.push(ended).push(steps).into()
    }
}
