//! Between the host objects of the game and the names the core keeps for them.

use crate::{AbilitySystemComponent, component_of};
use gas_core::signals::Actor;
use godot::prelude::*;

const CHILD: &str = "AbilitySystemComponent";
/// A method a node may have to say where its component is.
const ACCESSOR: &str = "get_ability_system_component";

/// The core's name for a node.
pub fn actor(node: &Gd<Node>) -> Actor {
    Actor::Object(node.instance_id().to_i64().cast_unsigned())
}

/// The node an actor names, if it is still alive.
pub fn node_of(actor: Actor) -> Option<Gd<Node>> {
    match actor {
        Actor::Entity(entity) => component_of(entity).map(Gd::upcast),
        Actor::Object(id) => {
            let id = InstanceId::try_from_i64(id.cast_signed())?;
            Gd::try_from_instance_id(id).ok()
        }
    }
}

fn said_by(node: &Gd<Node>) -> Option<Gd<AbilitySystemComponent>> {
    if !node.has_method(ACCESSOR) {
        return None;
    }
    let said = node.clone().try_call(ACCESSOR, &[]).ok()?;
    said.try_to::<Gd<AbilitySystemComponent>>().ok()
}

fn at_or_under(node: &Gd<Node>) -> Option<Gd<AbilitySystemComponent>> {
    if let Ok(component) = node.clone().try_cast::<AbilitySystemComponent>() {
        return Some(component);
    }
    let named = node.try_get_node_as::<AbilitySystemComponent>(CHILD);
    named.or_else(|| {
        let children = node.get_children();
        let mut children = children.iter_shared();
        children.find_map(|child| child.try_cast::<AbilitySystemComponent>().ok())
    })
}

/// The component of a node: what it says itself, else the node, a child of it
/// or of an ancestor.
pub fn find_for_node(node: &Gd<Node>) -> Option<Gd<AbilitySystemComponent>> {
    if let Some(component) = said_by(node) {
        return Some(component);
    }
    let mut candidate = Some(node.clone());
    while let Some(node) = candidate {
        if let Some(component) = at_or_under(&node) {
            return Some(component);
        }
        candidate = node.get_parent();
    }
    None
}
