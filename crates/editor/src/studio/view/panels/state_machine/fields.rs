//! The fields of the chosen part of a state machine.

use super::super::choices::{Offer, choice, input, muted, offers, toggle};
use super::say;
use crate::studio::contents::{
    MachineChosen, MachineMsg, MachinePick, MachineTyped, machine_flags, machine_issues,
    machine_state,
};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use crate::theme;
use iced::Element;
use iced::widget::{column, row, text};
use visual::semantic::{
    Animation, AnimationParameter, AnimationState, AnimationTransition, Clock, ParameterValue,
    PartId, Symbols,
};

mod marks;
mod motion;
mod rules;

const WIDE: u32 = 260;
/// Two of these and the space between them are as wide as one `WIDE`.
const NARROW: u32 = 126;

const STEP: &str = "Each physics step: the machine advances with the physics, after its parameters are given and before its notifies are heard, so a notify arrives at the same step at any frame rate.";
const PARAMETERS: &str = "A parameter is the variable of the class with the same name, boolean for a flag and float or integer for a number: logic sets it with that variable's Set node, and both start with the same value.";
const PRIORITY: &str = "Of the transitions that are ready, one that does not wait for the clip's end goes before one that does; then the lowest priority number; of equal numbers, the one made first.";
const PACE: &str = "The number parameter chosen here says how fast the whole machine plays, layers too: 1 as the clips are, 2 twice as fast, 0 still. A value below 0 plays backwards from where it is, and then the end of a clip is not reached.";
const SPEED: &str = "A speed of 1 plays the state as its clips are, 2 twice as fast, and 0 holds it still, so its end never comes. Below 0 plays backwards, from the end of the clip to its start. A number parameter, if chosen, multiplies it at each step; while it is below 0 the state plays the other way from where it is, and then the end is not reached.";
const ROOT: &str = "Root motion takes the movement of one track out of the clips. At each step the Vector3 and Quaternion variables named here are given how far it moved and turned, to read with their Get nodes.";

fn section<'a>(name: &'static str) -> Element<'a, Message> {
    crate::studio::view::frame::category(name)
}

impl Studio {
    /// A field of the chosen part.
    pub(super) fn part_input<'a>(
        &self,
        machine: &Animation,
        words: (&'static str, &'static str),
        part: MachineTyped,
        width: u32,
    ) -> Element<'a, Message> {
        let shown = self.contents.animation.text(part, machine);
        let typed = move |text| say(MachineMsg::Type(part, text));
        input(words, &shown, width, typed, say(MachineMsg::Commit(part)))
    }

    /// The list `list` of the chosen part.
    fn part_choice<'a>(
        &self,
        list: MachinePick,
        words: (&str, &str),
        entries: impl FnOnce() -> Vec<Offer>,
    ) -> Element<'a, Message> {
        let open = self.contents.animation.picking == Some(list);
        choice(open, say(MachineMsg::Pick(list)), words, entries)
    }

    /// The number parameter that says a speed, or none.
    fn speed_choice<'a>(
        &self,
        machine: &Animation,
        list: MachinePick,
        now: Option<PartId>,
        take: fn(Option<PartId>) -> MachineMsg,
    ) -> Element<'a, Message> {
        let named = now.map_or("none", |id| {
            let held = machine.parameter(id);
            held.map_or("removed parameter", |held| &*held.name)
        });
        self.part_choice(list, ("Speed parameter", named), || {
            let numbers = machine.parameters.iter();
            let numbers = numbers.filter(|held| matches!(held.start, ParameterValue::Number(_)));
            let numbers = numbers.map(|held| (Some(held.id), held.name.to_string()));
            let offered = std::iter::once((None, String::from("none"))).chain(numbers);
            let offered = offered.map(|(id, name)| Offer {
                name,
                chosen: now == id,
                take: say(take(id)),
            });
            offered.collect()
        })
    }

    pub(super) fn part_fields<'a>(
        &'a self,
        symbols: &'a Symbols,
        machine: &'a Animation,
        chosen: MachineChosen<'a>,
    ) -> Element<'a, Message> {
        let mut fields = column![].spacing(8).padding([4, 10]);
        // The list of new parameters opens under the tool that asks for it.
        if self.contents.animation.picking == Some(MachinePick::NewParameter) {
            fields = fields
                .push(section(
                    "Add a parameter for a boolean or number variable of the class",
                ))
                .push(offers(new_parameters(symbols, machine)));
        }
        let part = chosen.id();
        for issue in machine_issues(symbols, machine) {
            if issue.part == part {
                let why = text(issue.why).size(11).color(theme::colors().red);
                fields = fields.push(why);
            }
        }
        let own = match chosen {
            MachineChosen::Machine => self.whole_fields(symbols, machine),
            MachineChosen::State(held) => self.animation_state_fields(machine, held),
            MachineChosen::Layer(held) => self.layer_fields(machine, held),
            MachineChosen::Transition(held) => self.crossfade_fields(machine, held),
            MachineChosen::Parameter(held) => self.flag_fields(symbols, machine, held),
        };
        fields.push(own).into()
    }

    fn whole_fields<'a>(&self, symbols: &Symbols, machine: &Animation) -> Element<'a, Message> {
        let held = machine.class.and_then(|class| symbols.class(class));
        let now = match machine.class {
            None => "none",
            Some(_) => held.map_or("removed class", |class| &*class.name),
        };
        let class = self.part_choice(MachinePick::Class, ("Class that builds it", now), || {
            let none = (None, String::from("none"));
            let declared = symbols.classes.iter();
            let declared = declared.map(|class| (Some(class.id), class.name.to_string()));
            let offered = std::iter::once(none).chain(declared);
            let offered = offered.map(|(id, name)| Offer {
                name,
                chosen: machine.class == id,
                take: say(MachineMsg::Class(id)),
            });
            offered.collect()
        });
        let words = |clock| match clock {
            Clock::Idle => "Each frame",
            Clock::Physics => "Each physics step",
        };
        let moves = ("Moves", words(machine.clock));
        let step = self.part_choice(MachinePick::Step, moves, || {
            let offered = [Clock::Idle, Clock::Physics].map(|clock| Offer {
                name: String::from(words(clock)),
                chosen: machine.clock == clock,
                take: say(MachineMsg::Clock(clock)),
            });
            offered.into()
        });
        let path = ("AnimationPlayer path", "Path to the AnimationPlayer");
        let track = ("Root motion track", "Root motion track");
        let position = ("Movement variable", "Variable given the root motion");
        let rotation = ("Turn variable", "Variable given the root turn");
        let pace = self.speed_choice(
            machine,
            MachinePick::Pace,
            machine.speed_parameter,
            MachineMsg::Pace,
        );
        column![
            class,
            step,
            muted(STEP),
            pace,
            muted(PACE),
            self.part_input(machine, path, MachineTyped::Player, WIDE),
            muted("The path is from an instance of the class to the player with the clips."),
            muted(PARAMETERS),
            self.part_input(machine, track, MachineTyped::RootTrack, WIDE),
            row![
                self.part_input(machine, position, MachineTyped::RootPosition, WIDE),
                self.part_input(machine, rotation, MachineTyped::RootRotation, WIDE),
            ]
            .spacing(8)
            .wrap(),
            muted(ROOT),
        ]
        .spacing(8)
        .into()
    }

    fn animation_state_fields<'a>(
        &self,
        machine: &Animation,
        held: &AnimationState,
    ) -> Element<'a, Message> {
        let name = ("Name", "State name");
        let name = self.part_input(machine, name, MachineTyped::StateName, WIDE);
        if let Some(alias) = held.motion.alias() {
            let stands = self.alias_fields(machine, alias);
            return column![name, stands].spacing(8).into();
        }
        let starts = held.id == machine.entry;
        let entry: Element<'a, Message> = if starts {
            muted("The machine starts here. Set another state as the entry to delete this one.")
        } else {
            action("Set as entry", Some(say(MachineMsg::Entry))).into()
        };
        let speed = ("Speed", "Speed of the state");
        let speed = self.part_input(machine, speed, MachineTyped::Speed, NARROW);
        let paced = self.speed_choice(
            machine,
            MachinePick::SpeedBy,
            held.speed_parameter,
            MachineMsg::SpeedBy,
        );
        column![
            name,
            row![speed, paced].spacing(8).wrap(),
            muted(SPEED),
            self.motion_fields(machine, &held.motion),
            self.mark_fields(machine, MachineChosen::State(held)),
            entry,
        ]
        .spacing(8)
        .into()
    }

    fn crossfade_fields<'a>(
        &self,
        machine: &Animation,
        held: &AnimationTransition,
    ) -> Element<'a, Message> {
        // An alias is only ever a source.
        let ends = |list, label, now: PartId, other: PartId, take: fn(PartId) -> MachineMsg| {
            let words = (label, machine_state(machine, now));
            self.part_choice(list, words, || {
                let source = list == MachinePick::From;
                let offered = machine.states.iter().filter(|state| {
                    state.id != other && (source || state.motion.alias().is_none())
                });
                let offered = offered.map(|state| Offer {
                    name: state.name.to_string(),
                    chosen: state.id == now,
                    take: say(take(state.id)),
                });
                offered.collect()
            })
        };
        let from = ends(
            MachinePick::From,
            "From",
            held.from,
            held.to,
            MachineMsg::From,
        );
        let to = ends(MachinePick::To, "To", held.to, held.from, MachineMsg::To);
        let when = self.condition_fields(machine, held);
        let fade = ("Crossfade seconds", "Crossfade seconds");
        column![
            from,
            to,
            when,
            row![
                self.part_input(machine, fade, MachineTyped::Fade, NARROW),
                self.part_input(
                    machine,
                    ("Priority", "Priority"),
                    MachineTyped::Priority,
                    NARROW
                ),
            ]
            .spacing(8)
            .wrap(),
            muted(PRIORITY),
        ]
        .spacing(8)
        .into()
    }

    fn flag_fields<'a>(
        &self,
        symbols: &Symbols,
        machine: &Animation,
        held: &AnimationParameter,
    ) -> Element<'a, Message> {
        let flags = machine.class.map(|class| machine_flags(symbols, class));
        let is = flags.iter().flatten().find(|flag| flag.name == held.name);
        let now = is.map_or("none of this name", |flag| &*flag.name);
        let variable = self.part_choice(MachinePick::Variable, ("Variable", now), || {
            let offered = flags.iter().flatten().map(|flag| Offer {
                name: flag.name.to_string(),
                chosen: flag.name == held.name,
                take: say(MachineMsg::Variable(flag.clone())),
            });
            offered.collect()
        });
        let name = ("Name", "Parameter name");
        let start = match held.start {
            ParameterValue::Flag(start) => {
                toggle("Starts true", start, |start| say(MachineMsg::Starts(start)))
            }
            ParameterValue::Number(_) => {
                let words = ("Starts at", "Value the parameter starts with");
                self.part_input(machine, words, MachineTyped::ParameterStart, NARROW)
            }
        };
        column![
            self.part_input(machine, name, MachineTyped::ParameterName, WIDE),
            variable,
            start,
            muted(PARAMETERS),
        ]
        .spacing(8)
        .into()
    }
}

/// The variables of the class that no parameter is yet, and a new name.
fn new_parameters(symbols: &Symbols, machine: &Animation) -> Vec<Offer> {
    let flags = machine.class.map(|class| machine_flags(symbols, class));
    let free = flags.into_iter().flatten().filter(|flag| {
        let mut taken = machine.parameters.iter();
        !taken.any(|held| held.name == flag.name)
    });
    let offered = free.map(|flag| Offer {
        name: flag.name.to_string(),
        chosen: false,
        take: say(MachineMsg::AddParameter(Some(flag))),
    });
    let new = [
        ("New flag", MachineMsg::AddParameter(None)),
        ("New number", MachineMsg::AddNumber),
    ];
    let new = new.map(|(name, take)| Offer {
        name: String::from(name),
        chosen: false,
        take: say(take),
    });
    offered.chain(new).collect()
}
