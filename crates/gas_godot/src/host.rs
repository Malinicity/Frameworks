//! The one world of a running game, on the main thread.
//!
//! The world is taken out while it works, so a second borrow cannot exist.
//! While it tells its listeners something, it is lent back: the listener swaps
//! it into the host, a handler reaches it through [`with_world`] and it is
//! swapped out again. An empty world stands in its place meanwhile.

use crate::AbilitySystemComponent;
use crate::facade::Names;
use crate::values::Told;
use gas_core::identity::EntityId;
use gas_core::library::Library;
use gas_core::tags::{TagDeclarations, TagTable};
use gas_core::values::RandomSource;
use gas_core::world::{Limits, World, WorldConfig};
use godot::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorldUnavailable {
    /// `install` has not run, or `shutdown` has.
    NotInstalled,
    /// The world is inside a call that does not lend it.
    Busy,
    /// A stand-in world could not be made.
    NoStandIn,
}

impl WorldUnavailable {
    pub(crate) fn reason(self) -> &'static str {
        match self {
            Self::NotInstalled => "no world is installed",
            Self::Busy => "the world is at work",
            Self::NoStandIn => "no stand-in world could be made",
        }
    }
}

/// Work that waits for the world to be back.
type Later = Box<dyn FnOnce(&mut World)>;

#[derive(Default)]
struct Host {
    world: Option<World>,
    library: Option<Rc<Library>>,
    /// Empty worlds to stand in while the real one is lent, one per depth.
    spares: Vec<World>,
    components: HashMap<EntityId, InstanceId>,
    /// The `row_name` of each component that has one, told here so that an
    /// ability reads it while the component is borrowed.
    rows: HashMap<EntityId, String>,
    /// What the library and the world answered for the names the game asked by.
    names: Names,
    /// What signals have been told in, kept to be written again.
    told: Told,
    /// Entities whose node went while the world was at work.
    retiring: Vec<EntityId>,
    /// Work left for when the world is back, in the order it was asked.
    later: std::collections::VecDeque<Later>,
    /// How many pieces of work have the world out right now.
    depth: u32,
}

thread_local! {
    static HOST: RefCell<Host> = RefCell::default();
}

struct Still;

impl RandomSource for Still {
    fn randf(&mut self) -> f32 {
        0.0
    }
}

fn stand_in() -> Option<World> {
    let table = TagTable::build(&TagDeclarations::default()).ok()?;
    let limits = Limits {
        entities: 1,
        ..Limits::default()
    };
    World::new(WorldConfig {
        limits,
        table,
        random: Box::new(Still),
    })
    .ok()
}

/// Why a world and a library were not installed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstallError {
    /// A world is installed: `shutdown` comes first.
    AlreadyInstalled,
    /// The world is at work, or was when `shutdown` ran: it is not replaced under the work.
    Busy,
}

/// Counts the work that has the world out, so that nothing is installed under it.
struct Lease;

impl Lease {
    fn open(host: &mut Host) -> Self {
        host.depth = host.depth.saturating_add(1);
        Self
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        HOST.with_borrow_mut(|host| host.depth = host.depth.saturating_sub(1));
    }
}

fn same(current: &Option<Rc<Library>>, original: &Option<Rc<Library>>) -> bool {
    match (current, original) {
        (Some(current), Some(original)) => Rc::ptr_eq(current, original),
        (None, None) => true,
        _ => false,
    }
}

/// Make `world` the game's world and tell it every definition. Only one is
/// installed at a time, and none while the one there is at work.
pub fn install(mut world: World, library: Library) -> Result<(), InstallError> {
    let check = |host: &Host| {
        if host.library.is_some() {
            Err(InstallError::AlreadyInstalled)
        } else if host.depth != 0 || host.world.is_some() {
            Err(InstallError::Busy)
        } else {
            Ok(())
        }
    };
    HOST.with_borrow(check)?;
    crate::audit::say(&library, world.table());
    library.publish(&mut world);
    HOST.with_borrow_mut(|host| {
        check(host)?;
        host.world = Some(world);
        host.library = Some(Rc::new(library));
        Ok(())
    })
}

/// Whether work has the world out or lent: code of the game may be running under it.
pub(crate) fn at_work() -> bool {
    HOST.with_borrow(|host| host.depth > 0)
}

/// Drop the world. The library calls this before the engine unloads it.
pub fn shutdown() {
    crate::net::close();
    crate::cues::clear();
    #[cfg(debug_assertions)]
    crate::inspect::forget();
    let held = HOST.with_borrow_mut(|host| {
        // What is at work keeps counting: nothing is installed under it.
        let depth = host.depth;
        let held = std::mem::take(host);
        host.depth = depth;
        held
    });
    // Dropped outside the borrow: what the world holds may ask for the host.
    drop(held);
}

/// The definitions the game installed.
pub fn library() -> Option<Rc<Library>> {
    HOST.with_borrow(|host| host.library.clone())
}

/// Read or keep an answer for a name. `shutdown` drops them with the library.
pub(crate) fn with_names<R>(work: impl FnOnce(&mut Names) -> R) -> R {
    HOST.with_borrow_mut(|host| work(&mut host.names))
}

/// Take or give back the values signals are told in. `shutdown` drops them with the world.
pub(crate) fn with_told<R>(work: impl FnOnce(&mut Told) -> R) -> R {
    HOST.with_borrow_mut(|host| work(&mut host.told))
}

/// Work on the world. Call it from game code, signal handlers included.
pub fn with_world<R>(work: impl FnOnce(&mut World) -> R) -> Result<R, WorldUnavailable> {
    let (mut world, original, _lease) = HOST.with_borrow_mut(|host| {
        let library = host.library.clone().ok_or(WorldUnavailable::NotInstalled)?;
        let world = host.world.take().ok_or(WorldUnavailable::Busy)?;
        Ok::<_, WorldUnavailable>((world, Some(library), Lease::open(host)))
    })?;
    let result = work(&mut world);
    // A world is only given back to the library it was taken from.
    if HOST.with_borrow(|host| same(&host.library, &original)) {
        while let Some(entity) = HOST.with_borrow_mut(|host| host.retiring.pop()) {
            dispose(&mut world, entity);
        }
        while let Some(job) = HOST.with_borrow_mut(|host| host.later.pop_front()) {
            job(&mut world);
        }
    }
    let stale = HOST.with_borrow_mut(|host| {
        if same(&host.library, &original) && host.world.is_none() {
            host.world = Some(world);
            None
        } else {
            Some(world)
        }
    });
    drop(stale);
    Ok(result)
}

/// Work on the world now, or as soon as the work that has it is done. It is dropped when no world
/// is installed, for there is nothing left to work on.
pub fn with_world_or_later(work: impl FnOnce(&mut World) + 'static) {
    let cell = Rc::new(RefCell::new(Some(work)));
    fn run<F: FnOnce(&mut World)>(held: &RefCell<Option<F>>, world: &mut World) {
        if let Some(work) = held.borrow_mut().take() {
            work(world);
        }
    }
    let now = Rc::clone(&cell);
    if let Err(WorldUnavailable::Busy) = with_world(move |world| run(&now, world)) {
        HOST.with_borrow_mut(|host| {
            host.later
                .push_back(Box::new(move |world| run(&cell, world)));
        });
    }
}

/// Lend the world a listener was handed while `work` runs.
pub(crate) fn lend(world: &mut World, work: impl FnOnce()) -> Result<(), WorldUnavailable> {
    let (spare, original) = HOST.with_borrow_mut(|host| (host.spares.pop(), host.library.clone()));
    let mut spare = match spare {
        Some(spare) => spare,
        None => stand_in().ok_or(WorldUnavailable::NoStandIn)?,
    };
    std::mem::swap(world, &mut spare);
    let _lease = HOST.with_borrow_mut(|host| {
        host.world = Some(spare);
        Lease::open(host)
    });
    work();
    let lent = HOST.with_borrow_mut(|host| {
        let back = same(&host.library, &original);
        host.world.take().filter(|_| back)
    });
    let Some(mut lent) = lent else {
        // `shutdown` ran inside a handler: the stand-in stays.
        return Err(WorldUnavailable::NotInstalled);
    };
    std::mem::swap(world, &mut lent);
    HOST.with_borrow_mut(|host| host.spares.push(lent));
    Ok(())
}

pub(crate) fn enter(entity: EntityId, component: InstanceId) {
    HOST.with_borrow_mut(|host| host.components.insert(entity, component));
}

/// Disposing tells the node's last news, so it is forgotten afterwards.
fn dispose(world: &mut World, entity: EntityId) {
    // Already disposed by the game is as good.
    let _ = world.dispose(entity);
    HOST.with_borrow_mut(|host| {
        host.rows.remove(&entity);
        host.components.remove(&entity)
    });
}

pub(crate) fn name_row(entity: EntityId, row: String) {
    HOST.with_borrow_mut(|host| {
        if row.is_empty() {
            host.rows.remove(&entity)
        } else {
            host.rows.insert(entity, row)
        }
    });
}

/// The row of the game's tables that stands for `entity`, empty when none does.
pub fn row_of(entity: EntityId) -> String {
    HOST.with_borrow(|host| {
        host.rows
            .get(&entity)
            .map_or_else(String::new, String::clone)
    })
}

/// Dispose an entity whose node is leaving, now or when the world is free.
pub(crate) fn retire(entity: EntityId) {
    if with_world(|world| dispose(world, entity)) == Err(WorldUnavailable::Busy) {
        HOST.with_borrow_mut(|host| host.retiring.push(entity));
    }
}

/// Every entity that has a node, with it.
#[cfg(debug_assertions)]
pub(crate) fn components() -> Vec<(EntityId, InstanceId)> {
    HOST.with_borrow(|host| {
        let held = host.components.iter();
        held.map(|(entity, node)| (*entity, *node)).collect()
    })
}

/// The component that stands for `entity`, if it is still in the game.
pub fn component_of(entity: EntityId) -> Option<Gd<AbilitySystemComponent>> {
    let id = HOST.with_borrow(|host| host.components.get(&entity).copied())?;
    Gd::try_from_instance_id(id).ok()
}

#[cfg(test)]
mod tests;
