//! What a state or a layer plays, and the fields of a layer.

use super::super::super::choices::{Offer, input, muted, toggle};
use super::{NARROW, WIDE, say, section};
use crate::studio::contents::{MachineChosen, MachineMsg, MachinePick, MachineTyped};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use iced::Element;
use iced::widget::{column, row};
use visual::semantic::{
    Animation, AnimationLayer, AnimationMotion, BlendAxes, BlendSpace, BlendSync, LayerWeight,
    ParameterValue, PartId,
};
const PLAYS: [&str; 3] = ["one clip", "blend space, one axis", "blend space, two axes"];
const SYNCS: [(BlendSync, &str); 3] = [
    (BlendSync::Off, "unseen clips stand still"),
    (BlendSync::Independent, "unseen clips keep advancing"),
    (BlendSync::Cyclic, "all clips share one cycle"),
];
const GRID: &str = "A grid splits an axis from its minimum to its maximum; while it snaps, a place written or added lands on a line. Smoothing follows the parameter slowly, its time constant in seconds.";
const BRANCHES: &str = "A bone is named as skeleton:bone, such as Skeleton3D:Spine; the layer touches it and every bone below it.";
const PLACES: &str = "Number parameters place the blend: each point is a clip at a value of them. A space of two axes needs three points that are not in a line.";
const TRACKS: &str = "Tracks are named as the clips name them, such as Skeleton3D:Spine. With no track and no bone, the layer touches every track.";

/// The number parameters of `machine`, each as an offer of `take`.
fn numbers(
    machine: &Animation,
    now: Option<PartId>,
    take: impl Fn(PartId) -> MachineMsg,
) -> Vec<Offer> {
    let held = machine.parameters.iter();
    let held = held.filter(|held| matches!(held.start, ParameterValue::Number(_)));
    let offered = held.map(|held| Offer {
        name: held.name.to_string(),
        chosen: now == Some(held.id),
        take: say(take(held.id)),
    });
    offered.collect()
}

fn name_of(machine: &Animation, id: Option<PartId>) -> &str {
    let held = id.and_then(|id| machine.parameter(id));
    held.map_or(if id.is_some() { "removed" } else { "none" }, |held| {
        &*held.name
    })
}

impl Studio {
    /// The fields of what a state or a layer plays.
    pub(super) fn motion_fields<'a>(
        &self,
        machine: &Animation,
        motion: &AnimationMotion,
    ) -> Element<'a, Message> {
        let count = match motion {
            // An alias has fields of its own and is never here.
            AnimationMotion::Alias(_) => return column![].into(),
            AnimationMotion::Clip(_) => 0,
            AnimationMotion::Space(space) => match space.axes {
                BlendAxes::One(_) => 1,
                BlendAxes::Two(_) => 2,
            },
        };
        let now = PLAYS.get(count).map_or("", |held| held);
        let plays = self.part_choice(MachinePick::Plays, ("Plays", now), || {
            let offered = PLAYS.iter().enumerate().map(|(at, name)| Offer {
                name: String::from(*name),
                chosen: at == count,
                take: say(MachineMsg::Plays(at)),
            });
            offered.collect()
        });
        let played = match motion {
            AnimationMotion::Alias(_) => column![].into(),
            AnimationMotion::Clip(_) => column![
                self.part_input(machine, ("Clip", "Clip name"), MachineTyped::Clip, WIDE),
                muted("The clip is the name of an animation of the AnimationPlayer."),
            ]
            .spacing(8)
            .into(),
            AnimationMotion::Space(space) => self.space_fields(machine, space),
        };
        column![plays, played].spacing(8).into()
    }

    fn space_fields<'a>(&self, machine: &Animation, space: &BlendSpace) -> Element<'a, Message> {
        let plane = matches!(space.axes, BlendAxes::Two(_));
        let mut fields = column![muted(PLACES)].spacing(8);
        let [x, y] = space.axes.parameters();
        let axes: &[(u8, &str, Option<PartId>)] = if plane {
            &[(0, "First axis", x), (1, "Second axis", y)]
        } else {
            &[(0, "Axis", x)]
        };
        for (at, label, now) in axes.iter().copied() {
            let words = (label, name_of(machine, now));
            fields = fields.push(self.part_choice(MachinePick::Axis(at), words, || {
                numbers(machine, now, |id| MachineMsg::Axis(usize::from(at), id))
            }));
        }
        for at in (0..=u8::MAX).take(space.points.len()) {
            let clip = ("Point clip", "Clip of the point");
            let first = ("X", "Place on the first axis");
            let mut line = row![
                self.part_input(machine, clip, MachineTyped::PointClip(at), WIDE),
                self.part_input(machine, first, MachineTyped::PointX(at), NARROW),
            ]
            .spacing(8);
            if plane {
                let second = ("Y", "Place on the second axis");
                let y = self.part_input(machine, second, MachineTyped::PointY(at), NARROW);
                line = line.push(y);
            }
            let remove = action("Remove point", Some(say(MachineMsg::RemovePoint(at))));
            let line = line.push(remove).align_y(iced::alignment::Vertical::Bottom);
            fields = fields.push(line.wrap());
        }
        fields
            .push(action("+  Point", Some(say(MachineMsg::AddPoint))))
            .push(self.tuning_fields(machine, space))
            .into()
    }

    /// The grid and smoothing of each axis, and how the clips keep time.
    fn tuning_fields<'a>(&self, machine: &Animation, space: &BlendSpace) -> Element<'a, Message> {
        let count = match space.axes {
            BlendAxes::One(_) => 1,
            BlendAxes::Two(_) => 2,
        };
        let mut fields = column![muted(GRID)].spacing(8);
        let labels = ["Snap the first axis to its grid", "Snap the second axis"];
        for ((at, axis), label) in (0_u8..).zip(space.axis).take(count).zip(labels) {
            let low = ("Min", "Minimum of the axis");
            let high = ("Max", "Maximum of the axis");
            let cells = ("Divisions", "Divisions of the grid");
            let slow = ("Smoothing", "Smoothing in seconds");
            let line = row![
                self.part_input(machine, low, MachineTyped::AxisLow(at), NARROW),
                self.part_input(machine, high, MachineTyped::AxisHigh(at), NARROW),
                self.part_input(machine, cells, MachineTyped::AxisDivisions(at), NARROW),
                self.part_input(machine, slow, MachineTyped::AxisSmoothing(at), NARROW),
            ]
            .spacing(8);
            let snap = toggle(label, axis.snap, move |snap| {
                say(MachineMsg::Snap(usize::from(at), snap))
            });
            fields = fields.push(line.wrap()).push(snap);
        }
        let now = SYNCS.iter().find(|(held, _)| *held == space.sync);
        let now = now.map_or("", |(_, words)| words);
        let sync = self.part_choice(MachinePick::Sync, ("Sync", now), || {
            let offered = SYNCS.iter().map(|(held, words)| Offer {
                name: String::from(*words),
                chosen: *held == space.sync,
                take: say(MachineMsg::Sync(*held)),
            });
            offered.collect()
        });
        fields.push(sync).into()
    }

    pub(super) fn layer_fields<'a>(
        &self,
        machine: &Animation,
        held: &AnimationLayer,
    ) -> Element<'a, Message> {
        let name = ("Name", "Layer name");
        let by = match held.weight {
            LayerWeight::Fixed(_) => None,
            LayerWeight::Parameter(id) => Some(id),
        };
        let now = by.map_or("a fixed value", |id| name_of(machine, Some(id)));
        let weighed = self.part_choice(MachinePick::Weighed, ("Weight from", now), || {
            let fixed = Offer {
                name: String::from("a fixed value"),
                chosen: by.is_none(),
                take: say(MachineMsg::Weighed(None)),
            };
            let parameters = numbers(machine, by, |id| MachineMsg::Weighed(Some(id)));
            std::iter::once(fixed).chain(parameters).collect()
        });
        let mut weight = column![weighed].spacing(8);
        if by.is_none() {
            let words = ("Weight 0 to 1", "Layer weight");
            weight = weight.push(self.part_input(machine, words, MachineTyped::Weight, NARROW));
        }
        let shown = self.contents.animation.text(MachineTyped::Tracks, machine);
        let tracks = input(
            ("Tracks, separated by commas", "Tracks of the layer"),
            &shown,
            WIDE,
            |text| say(MachineMsg::Type(MachineTyped::Tracks, text)),
            say(MachineMsg::Commit(MachineTyped::Tracks)),
        );
        column![
            self.part_input(machine, name, MachineTyped::LayerName, WIDE),
            section("What it plays over the states and the layers before it"),
            self.motion_fields(machine, &held.motion),
            toggle(
                "Additive: add to what is below instead of replacing it",
                held.additive,
                |additive| say(MachineMsg::Additive(additive))
            ),
            weight,
            tracks,
            muted(TRACKS),
            self.part_input(
                machine,
                ("Bones and their descendants", "Bones of the layer"),
                MachineTyped::Branches,
                WIDE
            ),
            muted(BRANCHES),
            toggle(
                "Sync: clips keep advancing while the layer is not seen",
                held.sync,
                |synced| say(MachineMsg::LayerSynced(synced))
            ),
            self.mark_fields(machine, MachineChosen::Layer(held)),
        ]
        .spacing(8)
        .into()
    }
}
