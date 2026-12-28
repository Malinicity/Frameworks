//! What an alias stands for, and what a transition waits for.

use super::super::super::choices::{Offer, muted, offers};
use super::{NARROW, say, section};
use crate::studio::contents::{
    MachineMsg, MachinePick, MachineTyped, machine_offered, machine_when,
};
use crate::studio::view::action;
use crate::studio::{Message, Studio};
use iced::Element;
use iced::widget::column;
use visual::graph::Float;
use visual::semantic::{
    Animation, AnimationCondition, AnimationTransition, Comparison, StateAlias,
};

const TERMS: &str = "It is taken when all of its conditions hold.";
const ALIAS: &str = "An alias plays nothing. A transition from it leaves every state it stands for, each with the same condition, crossfade and priority, except the state it leads to.";

/// What the thing at `at` of `held` could be: what another does not say yet.
fn waits(machine: &Animation, held: &AnimationTransition, at: u8) -> Vec<Offer> {
    let now = held.when.get(usize::from(at)).copied();
    let kept = match now {
        Some(AnimationCondition::Compare {
            comparison,
            against,
            ..
        }) => (comparison, against),
        _ => (Comparison::Greater, Float::ZERO),
    };
    let free = machine_offered(machine, kept)
        .filter(|condition| now == Some(*condition) || !held.when.contains(condition));
    let offered = free.map(|condition| Offer {
        name: machine_when(machine, &[condition]),
        chosen: now == Some(condition),
        take: say(MachineMsg::Condition(at, condition)),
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

    /// Everything the transition waits for, each with how it compares a number.
    pub(super) fn condition_fields<'a>(
        &self,
        machine: &Animation,
        held: &AnimationTransition,
    ) -> Element<'a, Message> {
        let several = held.when.len() > 1;
        let mut fields = column![].spacing(8);
        for (at, condition) in (0_u8..).zip(&held.when) {
            fields = fields.push(self.one_condition(machine, held, (at, *condition)));
            if several {
                let removes = Some(say(MachineMsg::RemoveCondition(at)));
                fields = fields.push(action("Remove this condition", removes));
            }
        }
        let adds = Some(say(MachineMsg::AddCondition));
        fields
            .push(action("+  Condition", adds))
            .push(muted(TERMS))
            .into()
    }

    fn one_condition<'a>(
        &self,
        machine: &Animation,
        held: &AnimationTransition,
        (at, condition): (u8, AnimationCondition),
    ) -> Element<'a, Message> {
        let now = machine_when(machine, &[condition]);
        let when = self.part_choice(MachinePick::Condition(at), ("When", &now), || {
            waits(machine, held, at)
        });
        let AnimationCondition::Compare { comparison, .. } = condition else {
            return when;
        };
        let words = ("Is", comparison.operator());
        let compares = self.part_choice(MachinePick::Comparison(at), words, || {
            let offered = Comparison::ALL.into_iter().map(|offered| Offer {
                name: String::from(offered.operator()),
                chosen: offered == comparison,
                take: say(MachineMsg::Comparison(at, offered)),
            });
            offered.collect()
        });
        let words = ("Value", "Value the parameter is compared with");
        let against = self.part_input(machine, words, MachineTyped::Against(at), NARROW);
        column![when, compares, against].spacing(8).into()
    }
}
