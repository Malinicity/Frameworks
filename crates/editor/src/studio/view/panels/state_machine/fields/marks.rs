//! The notifies and curves of a state or layer.

use super::super::super::choices::{Offer, muted};
use super::{WIDE, say, section};
use crate::studio::contents::{
    MachineChosen, MachineMsg, MachinePick, MachineTyped, machine_clips,
};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use crate::uniform::uniform;
use iced::Element;
use iced::widget::{column, row};
use visual::semantic::{Animation, PartId};

/// The one width of the buttons that take a notify or a curve away.
const REMOVE: u32 = 130;
const MARKS: &str = "A notify emits the signal of the class with its name, which has no parameters, each time the clip passes its time while it is seen. A curve gives the float variable of the class with its name the value of its keys, written as time:value and separated by commas, blended as the clips are.";

impl Studio {
    /// The notifies and curves of the chosen state or layer.
    pub(super) fn mark_fields<'a>(
        &self,
        machine: &Animation,
        chosen: MachineChosen<'_>,
    ) -> Element<'a, Message> {
        let part = chosen.id();
        let clips = machine_clips(chosen);
        let mut fields = column![section("Notifies and curves"), muted(MARKS)].spacing(8);
        let notifies = machine.notifies.iter();
        for held in notifies.filter(|held| Some(held.part) == part) {
            let time = ("Time", "Time of the notify in seconds");
            let line = row![
                self.clip_of(&clips, held.id, &held.clip),
                self.part_input(
                    machine,
                    ("Signal", "Signal of the notify"),
                    MachineTyped::MarkName(held.id),
                    WIDE
                ),
                self.part_input(machine, time, MachineTyped::NotifyTime(held.id), WIDE),
                action("Remove notify", Some(say(MachineMsg::RemoveMark(held.id)))).width(REMOVE),
            ]
            .align_y(iced::alignment::Vertical::Bottom);
            fields = fields.push(line.spacing(8).wrap());
        }
        for held in machine.curves.iter().filter(|held| Some(held.part) == part) {
            let keys = ("Keys as time:value", "Keys of the curve");
            let line = row![
                self.clip_of(&clips, held.id, &held.clip),
                self.part_input(
                    machine,
                    ("Variable", "Variable of the curve"),
                    MachineTyped::MarkName(held.id),
                    WIDE
                ),
                self.part_input(machine, keys, MachineTyped::CurveKeys(held.id), WIDE),
                action("Remove curve", Some(say(MachineMsg::RemoveMark(held.id)))).width(REMOVE),
            ]
            .align_y(iced::alignment::Vertical::Bottom);
            fields = fields.push(line.spacing(8).wrap());
        }
        if clips.is_empty() {
            return fields.push(muted("Name a clip to key them on.")).into();
        }
        let add = uniform([
            action("+  Notify", Some(say(MachineMsg::AddNotify))),
            action("+  Curve", Some(say(MachineMsg::AddCurve))),
        ]);
        fields.push(add).into()
    }

    /// Which of `clips` the notify or curve `id` is on.
    fn clip_of<'a>(&self, clips: &[&str], id: PartId, now: &str) -> Element<'a, Message> {
        self.part_choice(MachinePick::MarkClip(id), ("Clip", now), || {
            let offered = clips.iter().map(|clip| Offer {
                name: String::from(*clip),
                chosen: *clip == now,
                take: say(MachineMsg::MarkClip(id, (*clip).into())),
            });
            offered.collect()
        })
    }
}
