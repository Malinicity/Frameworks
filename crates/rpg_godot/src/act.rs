//! What an action asks of the game, done through the one call each system
//! offers. A dialogue and a state tree act by this alone.

use crate::content::{Content, content};
use crate::{ItemBag, QuestJournal};
use dialogue_core::Action;
use dialogue_core::bridge::Stage;
use gas_core::identity::{ActivationId, EntityId};
use gas_core::world::{AbilityDefinition, World};
use gas_godot::with_world;
use godot::prelude::*;
use std::rc::Rc;

/// Do `action` for the entity `owner`, with its bag and journal when it has
/// them, and tell the bag's listeners when it moved an item. False when it was
/// refused or no content is installed.
pub fn perform(
    owner: EntityId,
    bag: Option<&mut Gd<ItemBag>>,
    mut journal: Option<&mut Gd<QuestJournal>>,
    action: Action,
) -> bool {
    let Some(content) = content() else {
        return false;
    };
    let mut bag = bag;
    let done = perform_with(&content, owner, &mut bag, &mut journal, action);
    if let Some(bag) = bag.filter(|_| done && moves_items(action)) {
        ItemBag::tell_changed(bag);
    }
    done
}

fn moves_items(action: Action) -> bool {
    matches!(
        action,
        Action::GiveItem { .. } | Action::TakeItem { .. } | Action::Trade { .. }
    )
}

/// Activate the ability at `ability` of `owner` on `target`, as an event of the
/// tag at `event`, and name the run it started. None when it was refused or no
/// content is installed. The world is the one the caller already holds.
pub fn aim(
    world: &mut World,
    owner: EntityId,
    ability: u32,
    event: u32,
    target: EntityId,
) -> Option<ActivationId> {
    let content = content()?;
    let mut stage = Stage {
        world,
        owner,
        keys: &content.keys,
        inventory: None,
        quests: None,
    };
    stage.aim(ability, event, target).ok()
}

/// The ability the installed game calls by this number.
pub fn ability_of(key: u32) -> Option<Rc<AbilityDefinition>> {
    let held = content()?;
    let at = usize::try_from(key).ok()?;
    held.keys.abilities.get(at).map(Rc::clone)
}

/// The same with the content already held, telling nobody.
pub(crate) fn perform_with(
    content: &Content,
    owner: EntityId,
    bag: &mut Option<&mut Gd<ItemBag>>,
    journal: &mut Option<&mut Gd<QuestJournal>>,
    action: Action,
) -> bool {
    // As the bag below: a journal that was freed is no journal.
    match (
        action,
        journal.as_mut().filter(|node| node.is_instance_valid()),
    ) {
        (Action::StartQuest(key), Some(journal)) => {
            journal.bind_mut().accept_id(quest_core::QuestId(key))
        }
        (Action::QuestEvent(key), Some(journal)) => {
            journal.bind_mut().hear_id(quest_core::EventKey(key))
        }
        _ => {
            // Only what moves items borrows the bag, and that tells nothing while
            // it runs: the rest tells signals whose hearers may ask the bag.
            // One that a hearer of an earlier action freed is no bag.
            let held = bag.as_mut().filter(|node| node.is_instance_valid());
            let mut items = held.filter(|_| moves_items(action));
            let performed = with_world(|world| {
                let mut at_bag = items.as_mut().map(|node| node.bind_mut());
                if at_bag.as_ref().is_some_and(|bag| bag.at_work()) {
                    return false;
                }
                let mut stage = Stage {
                    world,
                    owner,
                    keys: &content.keys,
                    inventory: at_bag.as_mut().and_then(|bag| bag.inventory.as_mut()),
                    quests: None,
                };
                stage.perform(action).is_ok()
            });
            performed.is_ok_and(|done| done)
        }
    }
}

impl ItemBag {
    /// How many units of the item at this row of its table the bag holds.
    pub fn units_of(&self, key: u32) -> u32 {
        let proto = inventory_core::ItemProtoId(key);
        let held = self.inventory.as_ref();
        held.map_or(0, |bag| bag.count_of(proto))
    }
}

impl QuestJournal {
    /// Where the quest at this row of its table stands, numbered as the log
    /// numbers states.
    pub fn state_of(&self, key: u32) -> u8 {
        let Some(log) = self.log() else {
            return 0;
        };
        let state = log.borrow().state(quest_core::QuestId(key));
        state.map_or(0, |state| state as u8)
    }
}
