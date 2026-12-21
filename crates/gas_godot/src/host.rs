//! The one world of a running game, on the main thread.
//!
//! The world is taken out while it works, so a second borrow cannot exist.
//! While it tells its listeners something, it is lent back: the listener swaps
//! it into the host, a handler reaches it through [`with_world`] and it is
//! swapped out again. An empty world stands in its place meanwhile.

use crate::AbilitySystemComponent;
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

#[derive(Default)]
struct Host {
    world: Option<World>,
    library: Option<Rc<Library>>,
    /// Empty worlds to stand in while the real one is lent, one per depth.
    spares: Vec<World>,
    components: HashMap<EntityId, InstanceId>,
    /// Entities whose node went while the world was at work.
    retiring: Vec<EntityId>,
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

/// Make `world` the game's world and tell it every definition.
pub fn install(mut world: World, library: Library) {
    library.publish(&mut world);
    HOST.with_borrow_mut(|host| {
        host.world = Some(world);
        host.library = Some(Rc::new(library));
    });
}

/// Drop the world. The library calls this before the engine unloads it.
pub fn shutdown() {
    crate::net::close();
    crate::cues::clear();
    let held = HOST.with_borrow_mut(std::mem::take);
    // Dropped outside the borrow: what the world holds may ask for the host.
    drop(held);
}

/// The definitions the game installed.
pub fn library() -> Option<Rc<Library>> {
    HOST.with_borrow(|host| host.library.clone())
}

/// Work on the world. Call it from game code, signal handlers included.
pub fn with_world<R>(work: impl FnOnce(&mut World) -> R) -> Result<R, WorldUnavailable> {
    let mut world = HOST.with_borrow_mut(|host| match host.world.take() {
        Some(world) => Ok(world),
        None if host.library.is_some() => Err(WorldUnavailable::Busy),
        None => Err(WorldUnavailable::NotInstalled),
    })?;
    let result = work(&mut world);
    while let Some(entity) = HOST.with_borrow_mut(|host| host.retiring.pop()) {
        dispose(&mut world, entity);
    }
    HOST.with_borrow_mut(|host| {
        if host.library.is_some() {
            host.world = Some(world);
        }
    });
    Ok(result)
}

/// Lend the world a listener was handed while `work` runs.
pub(crate) fn lend(world: &mut World, work: impl FnOnce()) -> Result<(), WorldUnavailable> {
    let spare = HOST.with_borrow_mut(|host| host.spares.pop());
    let mut spare = match spare {
        Some(spare) => spare,
        None => stand_in().ok_or(WorldUnavailable::NoStandIn)?,
    };
    std::mem::swap(world, &mut spare);
    HOST.with_borrow_mut(|host| host.world = Some(spare));
    work();
    let Some(mut lent) = HOST.with_borrow_mut(|host| host.world.take()) else {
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
    HOST.with_borrow_mut(|host| host.components.remove(&entity));
}

/// Dispose an entity whose node is leaving, now or when the world is free.
pub(crate) fn retire(entity: EntityId) {
    if with_world(|world| dispose(world, entity)) == Err(WorldUnavailable::Busy) {
        HOST.with_borrow_mut(|host| host.retiring.push(entity));
    }
}

/// The component that stands for `entity`, if it is still in the game.
pub fn component_of(entity: EntityId) -> Option<Gd<AbilitySystemComponent>> {
    let id = HOST.with_borrow(|host| host.components.get(&entity).copied())?;
    Gd::try_from_instance_id(id).ok()
}
