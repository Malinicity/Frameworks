//! A reward whose events cannot be sent (E03): the payment brings a tag, a passive of the
//! owner answers it by taking its own actor out of the world, and the event of the reward,
//! sent after everything else, finds nobody to hear it.

use super::{count, made, make, name, yes};
use crate::listen::Ears;
use gas_core::identity::EntityId;
use gas_core::tags::{Operator, TagQuery, TagQueryExpression};
use gas_core::world::{
    Ability, AbilityCx, AbilityDefinition, ActivationPolicy, Flow, GrantOptions,
};
use gas_godot::{AbilitySystemComponent, with_world};
use godot::prelude::*;
use std::rc::Rc;

/// The tag the reward of the wolf hunt brings with its blessing.
const BLESSED: &str = "State.Blessed";

struct Vanishes;

impl Ability for Vanishes {
    fn activate(&self, cx: &mut AbilityCx<'_>) -> Flow {
        let owner = cx.entity();
        // Whether it left is asked of the world by the receipt.
        let _ = cx.world.dispose(owner);
        Flow::Returned
    }
}

fn vanishes_when_blessed(owner: EntityId) -> bool {
    with_world(|world| {
        let Some(blessed) = world.table().find(BLESSED) else {
            return false;
        };
        let factory = Rc::new(|| Some(Box::new(Vanishes) as Box<dyn Ability>));
        let mut passive = AbilityDefinition::new(factory);
        passive.name = "Vanishes".to_owned();
        passive.activation_policy = ActivationPolicy::Passive;
        passive.activation_required = TagQuery::new(TagQueryExpression {
            operator: Operator::AllOf,
            tags: vec![blessed],
            expressions: Vec::new(),
        });
        world
            .grant(owner, &Rc::new(passive), GrantOptions::default())
            .is_ok()
    })
    .is_ok_and(|granted| granted)
}

pub fn events(hero: Gd<Node>, ears: &Ears) -> Vec<(&'static str, bool)> {
    made(probe(hero, ears), "a_reward_can_lose_its_events")
}

fn probe(hero: Gd<Node>, ears: &Ears) -> Option<Vec<(&'static str, bool)>> {
    let mut parent = hero.get_parent()?;
    let mut mortal = Node::new_alloc();
    parent.add_child(&mortal);
    let mut body = make("AbilitySystemComponent")?;
    let sets: Array<GString> = [GString::from("combatant")].into_iter().collect();
    body.set("attribute_sets", &sets.to_variant());
    mortal.add_child(&body);
    let mut bag = make("ItemBag")?;
    bag.set_name("Pack");
    mortal.add_child(&bag);
    let mut journal = make("QuestJournal")?;
    journal.set("bag", &NodePath::from("../Pack").to_variant());
    mortal.add_child(&journal);
    ears.follow(&journal, "reward_events_lost");
    let owner = body
        .try_cast::<AbilitySystemComponent>()
        .ok()?
        .bind()
        .entity()?;

    let mut ask = journal.upcast::<Object>();
    let mut held = bag.upcast::<Object>();
    let accepted = ask.call("accept_quest", &[name("hunt_wolves")]);
    ask.call("hear_event", &[name("kill_wolf"), 2.to_variant()]);
    let armed = vanishes_when_blessed(owner);
    let before = ears.count("reward_events_lost");
    let paid = ask.call("turn_in_quest", &[name("hunt_wolves")]);
    let left = with_world(|world| !world.contains(owner)).is_ok_and(|left| left);
    let told = ears.count("reward_events_lost") == before + 1
        && ears.said("reward_events_lost").as_deref() == Some("hunt_wolves, 1");
    let again = ask.call("turn_in_quest", &[name("hunt_wolves")]);
    let once = ears.count("reward_events_lost") == before + 1
        && count(&held.call("count_of", &[name("sword")])) == Some(1)
        && count(&ask.call("quest_state", &[name("hunt_wolves")])) == Some(3);
    mortal.free();
    Some(vec![
        (
            "a_reward_says_how_many_of_its_events_were_lost",
            yes(&accepted) && armed && yes(&paid) && left && told,
        ),
        (
            "a_payment_that_lost_events_is_not_repeated",
            !yes(&again) && once,
        ),
    ])
}
