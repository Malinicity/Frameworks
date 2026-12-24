//! An actor saved while it wears something: its record leaves out what the item brings, and
//! the bag's own record brings it back once.

use super::bags::{brought, wear};
use super::{made, make, name, yes};
use godot::prelude::*;

pub(super) fn worn(foe: Gd<Node>) -> Vec<(&'static str, bool)> {
    made(probe(foe), "an_actor_can_be_saved_with_its_bag")
}

fn probe(foe: Gd<Node>) -> Option<Vec<(&'static str, bool)>> {
    let mut parent = foe.get_parent()?;
    let mut actor = foe.upcast::<Object>();
    // The staff is only worn by one who is blessed.
    actor.call("apply_effect", &[name("Blessing"), 1.0.to_variant()]);
    let bare = brought(&mut actor);
    let bag = make("ItemBag")?;
    parent.add_child(&bag);
    let mut held = bag.clone().upcast::<Object>();

    // The sword brings a tag and an attribute, the staff the grants of an ability.
    let mut shown = true;
    let mut loaded = true;
    let mut apart = [true; 3];
    let mut once = true;
    for item in ["sword", "staff"] {
        let equipped = wear(&mut held, item);
        let dressed = brought(&mut actor);
        shown &= equipped && dressed != bare;
        let entity = actor.call("save_state", &[]);
        let kept = held.call("save_bytes", &[]);
        loaded &= yes(&actor.call("load_state", std::slice::from_ref(&entity)));
        let alone = brought(&mut actor);
        apart[0] &= alone.0 == bare.0;
        apart[1] &= alone.1 == bare.1;
        apart[2] &= alone.2 == bare.2;
        let bag_back = yes(&held.call("load_bytes", std::slice::from_ref(&kept)));
        once &= bag_back && brought(&mut actor) == dressed;
        held.call("unequip_slot", &[name("hand")]);
        once &= brought(&mut actor) == bare;
        let at = held.call("find_item", &[name(item)]);
        held.call("remove_item", &[at]);
    }
    bag.free();
    actor.call("remove_effect", &[name("Blessing")]);
    Some(vec![
        ("an_actor_shows_what_it_wears", shown),
        ("the_record_of_a_dressed_actor_loads", loaded),
        ("the_record_leaves_out_a_worn_tag", apart[0]),
        ("the_record_leaves_out_a_worn_attribute", apart[1]),
        ("the_record_leaves_out_a_worn_ability", apart[2]),
        ("loading_the_bag_after_it_brings_that_once", once),
    ])
}
