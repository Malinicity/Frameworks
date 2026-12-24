//! What an alias stands for, and what a transition waits for.

use super::super::super::choices::{Offer, muted, offers};
use super::{NARROW, say, section};
use crate::studio::contents::{MachineMsg, MachinePick, MachineTyped, machine_when};
use crate::studio::{Message, Studio};
use iced::Element;
use iced::widget::column;
use visual::graph::Float;
use visual::semantic::{
    Animation, AnimationCondition, AnimationTransition, Comparison, ParameterValue, StateAlias,
};

const ALIAS: &str = "An alias plays nothing. A transition from it leaves every state it stands for, each with the same condition, crossfade and priority, except the state it leads to.";

/// The clip's end, each flag and each number to compare.
fn waits(machine: &Animation, held: &AnimationTransition) -> Vec<Offer> {
    let (comparison, against) = match held.condition {
        AnimationCondition::Compare {
            comparison,
            against,
            ..
        } => (comparison, against),
        AnimationCondition::AtEnd | AnimationCondition::Parameter(_) => {
            (Comparison::Greater, Float::ZERO)
        }
    };
    let end = (AnimationCondition::AtEnd, String::from("clip end"));
    let parameters = machine.parameters.iter().map(|parameter| {
        let id = parameter.id;
        match parameter.start {
            ParameterValue::Flag(_) => {
                let name = [&parameter.name, " is true"].concat();
                (AnimationCondition::Parameter(id), name)
            }
            ParameterValue::Number(_) => {
                let condition = AnimationCondition::Compare {
                    parameter: id,
                    comparison,
                    against,
                };
                let name = [&parameter.name, " compared"].concat();
                (condition, name)
            }
        }
    });
    let offered = std::iter::once(end).chain(parameters);
    let offered = offered.map(|(condition, name)| Offer {
        name,
        chosen: held.condition == condition,
        take: say(MachineMsg::Condition(condition)),
    });
    offered.collect()
}

impl Studio {
    /// The states the alias stands for.
    pub(super) fn alias_fields<'a>(
        &self,
        machine: &Animation,
        alias: &StateAlias,
    ) -> Element<'a, Message> {
        let every = Offer {
            name: String::from("every state"),
            chosen: *alias == StateAlias::Every,
            take: say(MachineMsg::Stands(None)),
        };
        let states = machine.states.iter();
        let states = states.filter(|held| held.motion.alias().is_none());
        let each = states.map(|held| Offer {
            name: held.name.to_string(),
            chosen: alias.covers(held.id),
            take: say(MachineMsg::Stands(Some(held.id))),
        });
        let offered = std::iter::once(every).chain(each).collect();
        column![section("Stands for"), offers(offered), muted(ALIAS)]
            .spacing(8)
            .into()
    }

    /// What the transition waits for, and how it compares a number.
    pub(super) fn condition_fields<'a>(
        &self,
        machine: &Animation,
        held: &AnimationTransition,
    ) -> Element<'a, Message> {
        let now = match held.condition {
            AnimationCondition::Compare { parameter, .. } => {
                let held = machine.parameter(parameter);
                let name = held.map_or("removed parameter", |held| &*held.name);
                [name, " compared"].concat()
            }
            condition => machine_when(machine, condition),
        };
        let when = self.part_choice(MachinePick::Condition, ("When", &now), || {
            waits(machine, held)
        });
        let AnimationCondition::Compare { comparison, .. } = held.condition else {
            return when;
        };
        let words = ("Is", comparison.operator());
        let compares = self.part_choice(MachinePick::Comparison, words, || {
            let offered = Comparison::ALL.into_iter().map(|offered| Offer {
                name: String::from(offered.operator()),
                chosen: offered == comparison,
                take: say(MachineMsg::Comparison(offered)),
            });
            offered.collect()
        });
        let words = ("Value", "Value the parameter is compared with");
        let against = self.part_input(machine, words, MachineTyped::Against, NARROW);
        column![when, compares, against].spacing(8).into()
    }
}
