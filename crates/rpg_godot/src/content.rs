//! What a game declares for its items, quests and dialogues, by name.
//!
//! The cores know numbers; a graph speaks names. The game installs one
//! `Content` that says which name is which number, and the nodes of this crate
//! look names up in it. Nothing here changes after `install`.

use dialogue_core::bridge::Keys;
use dialogue_core::{DialogueId, Library, SnapshotError, StateId};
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
    mut content: Content,
) -> Result<(), InstallError> {
    if CONTENT.with_borrow(Option::is_some) {
        return Err(InstallError::AlreadyInstalled);
    }
    name_saves(&mut content);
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

/// Gives the cores the names the game declared, which are what their saved records hold. Names
/// that cannot be told apart are left out, and saving then says so.
fn name_saves(content: &mut Content) {
    let catalog = (*content.catalog)
        .clone()
        .with_item_names(&content.items)
        .and_then(|catalog| catalog.with_slot_names(&content.slots));
    match catalog {
        Ok(catalog) => content.catalog = Rc::new(catalog),
        Err(_) => fail(&["RPG: the names of items or slots cannot be saved under."]),
    }
    let book = (*content.book)
        .clone()
        .with_quest_names(&content.quests)
        .and_then(|book| book.with_level_names(&content.levels));
    match book {
        Ok(book) => content.book = Rc::new(book),
        Err(_) => fail(&["RPG: the names of quests or levels cannot be saved under."]),
    }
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

/// Why a record could not be read or written, for a message.
pub(crate) fn why(error: SnapshotError) -> &'static str {
    match error {
        SnapshotError::Content => {
            "something in it has no name to be kept under, or it was written for other content \
             and names none"
        }
        SnapshotError::WrongKind | SnapshotError::BadMagic => "it is not a record of this kind",
        SnapshotError::Version => "it is of a version this game does not read",
        SnapshotError::TooLarge => "it is too large",
        SnapshotError::Truncated | SnapshotError::Damaged | SnapshotError::Trailing => {
            "it is damaged"
        }
        SnapshotError::Invalid => "it holds a value the content does not allow",
    }
}

/// A refusal the game can meet in a correct run, such as a saved record that no longer applies.
pub(crate) fn warn(parts: &[&str]) {
    let text = parts.concat();
    godot::global::push_warning(&[GString::from(&text).to_variant()]);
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

    pub(crate) fn item_name(&self, id: ItemProtoId) -> &'static str {
        self.items
            .iter()
            .find(|(_, held)| *held == id)
            .map_or("", |(name, _)| name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gas_core::library::Library as Definitions;
    use gas_core::tags::{TagDeclarations, TagTable};
    use gas_core::values::RandomSource;
    use gas_core::world::{Limits, WorldConfig};
    use inventory_core::CatalogBuilder;
    use quest_core::BookBuilder;

    struct Still;

    impl RandomSource for Still {
        fn randf(&mut self) -> f32 {
            0.0
        }
    }

    struct Silent;

    impl Library for Silent {
        fn script(&self, _: DialogueId) -> Option<&dyn dialogue_core::Script> {
            None
        }
    }

    /// Every test starts and ends with nothing installed, even when it fails.
    struct Scope;

    impl Drop for Scope {
        fn drop(&mut self) {
            forget_game();
        }
    }

    fn world() -> Option<World> {
        let table = TagTable::build(&TagDeclarations::default()).ok()?;
        World::new(WorldConfig {
            limits: Limits {
                entities: 1,
                ..Limits::default()
            },
            table,
            random: Box::new(Still),
        })
        .ok()
    }

    fn content_of(memory_schema: u64) -> Option<Content> {
        Some(Content {
            catalog: Rc::new(CatalogBuilder::new().build()),
            rules: Rules {
                grid: None,
                capacity: None,
                max_items: 1,
            },
            items: Vec::new(),
            slots: Vec::new(),
            kits: Kits::new(),
            book: Rc::new(BookBuilder::new().build().ok()?),
            quests: Vec::new(),
            events: Vec::new(),
            levels: Vec::new(),
            rewards: Rewards::new(),
            item_levels: Vec::new(),
            attribute_levels: Vec::new(),
            tag_levels: Vec::new(),
            scripts: Box::new(Silent),
            talks: Vec::new(),
            memory_vars: 0,
            memory_shape: Vec::new(),
            memory_schema,
            keys: Keys {
                tags: Vec::new(),
                abilities: Vec::new(),
            },
        })
    }

    fn put(memory_schema: u64) -> Result<(), InstallError> {
        let (Some(world), Some(content)) = (world(), content_of(memory_schema)) else {
            return Err(InstallError::Busy);
        };
        install_game(world, Definitions::default(), content)
    }

    fn live() -> Option<u64> {
        content().map(|held| held.memory_schema)
    }

    /// What is seen is the first content, the second or none, never one beside the world of the
    /// other.
    #[test]
    fn the_content_is_seen_only_beside_the_library_it_was_installed_with() {
        let _scope = Scope;
        assert_eq!(put(1), Ok(()));
        let kept = content();
        assert_eq!(put(2), Err(InstallError::AlreadyInstalled));
        let inside = gas_godot::with_world(|_| (put(2), live()));
        assert_eq!(inside, Ok((Err(InstallError::AlreadyInstalled), Some(1))));
        assert!(current(&kept).is_some());

        forget_game();
        assert_eq!((live(), current(&kept).is_some()), (None, false));
        assert_eq!(put(2), Ok(()));
        // A node that kept the first content cannot work with the second world.
        assert_eq!((live(), current(&kept).is_some()), (Some(2), false));

        // The world replaced on its own leaves no content rather than the old one.
        gas_godot::shutdown();
        let Some(other) = world() else { return };
        assert_eq!(gas_godot::install(other, Definitions::default()), Ok(()));
        assert_eq!(live(), None);
    }

    /// What the game declared by name is what the cores write in saved records.
    #[test]
    fn the_cores_are_given_the_names_the_game_declared() {
        let _scope = Scope;
        let proto = inventory_core::ItemPrototype {
            size: (1, 1),
            mass: inventory_core::Mass(1),
            max_stack: 1,
            slots: inventory_core::SlotSet::default(),
            fills: 0,
            state: inventory_core::StateSchema::none(),
        };
        let mut items = CatalogBuilder::new();
        let potion = items.add(proto).ok();
        let (Some(potion), Some(world), Some(mut held)) = (potion, world(), content_of(1)) else {
            return;
        };
        held.catalog = Rc::new(items.build());
        held.items = vec![("Potion", potion)];
        assert_eq!(install_game(world, Definitions::default(), held), Ok(()));
        let live = content();
        let name = live
            .as_ref()
            .and_then(|held| held.catalog.item_name(potion));
        assert_eq!(name, Some("Potion"));
    }

    #[test]
    fn a_shutdown_under_the_work_leaves_no_content_until_a_clean_install() {
        let _scope = Scope;
        assert_eq!(put(1), Ok(()));
        let inside = gas_godot::with_world(|_| {
            forget_game();
            (put(2), live())
        });
        assert_eq!(inside, Ok((Err(InstallError::Busy), None)));
        assert_eq!(live(), None);
        assert_eq!(put(2), Ok(()));
        assert_eq!(live(), Some(2));
    }
}
