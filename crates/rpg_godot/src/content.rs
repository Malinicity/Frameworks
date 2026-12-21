//! What a game declares for its items, quests and dialogues, by name.
//!
//! The cores know numbers; a graph speaks names. The game installs one
//! `Content` that says which name is which number, and the nodes of this crate
//! look names up in it. Nothing here changes after `install`.

use dialogue_core::bridge::Keys;
use dialogue_core::{DialogueId, Library, StateId};
use gas_core::world::World;
pub use gas_godot::InstallError;
use godot::prelude::*;
use inventory_core::equipment::Kits;
use inventory_core::{Catalog, ItemProtoId, Rules, SlotId};
use quest_core::reward::Rewards;
use quest_core::{Book, EventKey, LevelKey, QuestId};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// A dialogue the game can start: its number and the point it starts at.
pub struct Talk {
    pub name: &'static str,
    pub id: DialogueId,
    pub entry: StateId,
}

pub struct Content {
    pub catalog: Rc<Catalog>,
    pub rules: Rules,
    pub items: Vec<(&'static str, ItemProtoId)>,
    pub slots: Vec<(&'static str, SlotId)>,
    pub kits: Kits,
    pub book: Rc<Book>,
    pub quests: Vec<(&'static str, QuestId)>,
    pub events: Vec<(&'static str, EventKey)>,
    pub levels: Vec<(&'static str, LevelKey)>,
    pub rewards: Rewards,
    /// Levels that follow how many of an item the bag holds.
    pub item_levels: Vec<(ItemProtoId, LevelKey)>,
    /// Levels that follow an attribute of the entity.
    pub attribute_levels: Vec<(gas_core::identity::AttributeId, LevelKey)>,
    /// Levels that follow a tag's count, by the tag's dotted name.
    pub tag_levels: Vec<(&'static str, LevelKey)>,
    pub scripts: Box<dyn Library>,
    pub talks: Vec<Talk>,
    /// How many saved variables a player's dialogue memory has, and the states of each dialogue.
    pub memory_vars: usize,
    pub memory_shape: Vec<(DialogueId, usize)>,
    /// The signature of the dialogues and what their keys mean: a memory saved under another is refused.
    pub memory_schema: u64,
    pub keys: Keys,
}

/// The content of the game and the library of the installation it belongs to.
struct Installed {
    content: Rc<Content>,
    library: Weak<gas_core::library::Library>,
}

thread_local! {
    static CONTENT: RefCell<Option<Installed>> = const { RefCell::new(None) };
}

/// Make the world, the library and `content` the game's, or none of them. The
/// library calls [`forget_game`] before the engine unloads it.
pub fn install_game(
    world: World,
    library: gas_core::library::Library,
    content: Content,
) -> Result<(), InstallError> {
    if CONTENT.with_borrow(Option::is_some) {
        return Err(InstallError::AlreadyInstalled);
    }
    gas_godot::install(world, library)?;
    let Some(held) = gas_godot::library() else {
        gas_godot::shutdown();
        return Err(InstallError::Busy);
    };
    let content = Rc::new(content);
    CONTENT.with_borrow_mut(|slot| {
        *slot = Some(Installed {
            content,
            library: Rc::downgrade(&held),
        });
    });
    Ok(())
}

/// Forget the content, then the world: idempotent.
pub fn forget_game() {
    CONTENT.with_borrow_mut(|held| *held = None);
    gas_godot::shutdown();
}

/// A count as the Godot integer, saturating where it cannot fit.
pub(crate) fn whole<T: TryInto<i64>>(count: T) -> i64 {
    let Ok(value) = count.try_into() else {
        return i64::MAX;
    };
    value
}

/// The content of the installation that is live: the one whose library is the active one.
pub(crate) fn content() -> Option<Rc<Content>> {
    let active = gas_godot::library()?;
    CONTENT.with_borrow(|held| {
        let held = held.as_ref()?;
        let same = held
            .library
            .upgrade()
            .is_some_and(|library| Rc::ptr_eq(&library, &active));
        same.then(|| Rc::clone(&held.content))
    })
}

/// What a node kept of the content, if that content is still the live one.
pub(crate) fn current(kept: &Option<Rc<Content>>) -> Option<Rc<Content>> {
    let live = content()?;
    kept.as_ref()
        .filter(|held| Rc::ptr_eq(held, &live))
        .cloned()
}

pub(crate) fn fail(parts: &[&str]) {
    let text = parts.concat();
    godot::global::push_error(&[GString::from(&text).to_variant()]);
}

fn by_name<T: Copy>(table: &[(&'static str, T)], name: &str) -> Option<T> {
    table
        .iter()
        .find(|(held, _)| *held == name)
        .map(|(_, id)| *id)
}

impl Content {
    pub(crate) fn item(&self, name: &str) -> Option<ItemProtoId> {
        by_name(&self.items, name).or_else(|| {
            fail(&["RPG: no item is named ", name]);
            None
        })
    }

    pub(crate) fn slot(&self, name: &str) -> Option<SlotId> {
        by_name(&self.slots, name).or_else(|| {
            fail(&["RPG: no equipment slot is named ", name]);
            None
        })
    }

    pub(crate) fn quest(&self, name: &str) -> Option<QuestId> {
        by_name(&self.quests, name).or_else(|| {
            fail(&["RPG: no quest is named ", name]);
            None
        })
    }

    pub(crate) fn event(&self, name: &str) -> Option<EventKey> {
        by_name(&self.events, name).or_else(|| {
            fail(&["RPG: no quest event is named ", name]);
            None
        })
    }

    pub(crate) fn level(&self, name: &str) -> Option<LevelKey> {
        by_name(&self.levels, name).or_else(|| {
            fail(&["RPG: no quest level is named ", name]);
            None
        })
    }

    pub(crate) fn quest_name(&self, id: QuestId) -> &'static str {
        self.quests
            .iter()
            .find(|(_, held)| *held == id)
            .map_or("", |(name, _)| name)
    }

    pub(crate) fn item_name(&self, id: ItemProtoId) -> &'static str {
        self.items
            .iter()
            .find(|(_, held)| *held == id)
            .map_or("", |(name, _)| name)
    }
}
