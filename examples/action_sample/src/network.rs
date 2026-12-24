//! The same story over a real wire: one process is the authority and runs it,
//! the other joins and must end up seeing what the authority did.

use crate::rules::{HEALTH, MANA};
use gas_core::identity::EntityId;
use gas_core::net::{Role, Session};
use gas_godot::{AbilitySystemComponent, library, open_net};
use godot::classes::{ENetMultiplayerPeer, Node, SceneMultiplayer};
use godot::global::Error;
use godot::prelude::*;

const PORT: i32 = 27_015;
const ADDRESS: &str = "127.0.0.1";
const AUTHORITY: i64 = 1;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Alone,
    Host,
    Join,
}

/// Which part this process plays, from what follows `--` on the command line.
pub fn part() -> Part {
    let args = godot::classes::Os::singleton().get_cmdline_user_args();
    let has = |word: &str| args.as_slice().iter().any(|arg| *arg == word);
    if has("--host") {
        Part::Host
    } else if has("--join") {
        Part::Join
    } else {
        Part::Alone
    }
}

/// The port `--port=N` names, so that a check can take one that is free.
fn port() -> i32 {
    let args = godot::classes::Os::singleton().get_cmdline_user_args();
    let named = args.as_slice().iter().find_map(|arg| {
        let arg = arg.to_string();
        arg.strip_prefix("--port=")?.parse().ok()
    });
    match named {
        Some(port) => port,
        None => PORT,
    }
}

/// Whether no other process has joined the wire of `node`.
pub fn alone(node: &Gd<Node>) -> bool {
    node.get_multiplayer()
        .is_none_or(|api| api.get_peers().is_empty())
}

/// What this process holds of the hero and the foe.
fn state((hero, foe): (EntityId, EntityId)) -> Option<String> {
    let read = |entity, attribute| Some(super::read(entity, attribute)?.to_string());
    Some(
        [
            "STATE foe_health=",
            &read(foe, HEALTH)?,
            " hero_health=",
            &read(hero, HEALTH)?,
            " hero_mana=",
            &read(hero, MANA)?,
        ]
        .concat(),
    )
}

/// Say the state whenever it changes: both sides must end saying the same.
pub fn tell(entities: Option<(EntityId, EntityId)>, said: &mut String) {
    if let Some(line) = entities.and_then(state).filter(|line| line != said) {
        super::say(&line);
        *said = line;
    }
}

/// Open the wire and the session of this process. Whether both are up.
pub fn open(node: &Gd<Node>, part: Part) -> bool {
    let mut peer = ENetMultiplayerPeer::new_gd();
    // Both sides are on this machine: the authority listens nowhere else.
    peer.set_bind_ip(ADDRESS);
    let started = match part {
        Part::Host => peer.create_server(port()),
        _ => peer.create_client(ADDRESS, port()),
    };
    if started != Error::OK {
        return false;
    }
    let me = if part == Part::Host {
        AUTHORITY
    } else {
        i64::from(peer.get_unique_id())
    };
    let mut api = SceneMultiplayer::new_gd();
    api.set_multiplayer_peer(&peer);
    let mut tree = node.get_tree();
    tree.set_multiplayer(&api);
    let Some(catalog) = library().map(|held| held.catalog().clone()) else {
        return false;
    };
    let role = if part == Part::Host {
        Role::Authority
    } else {
        Role::Client
    };
    open_net(Session::new(role, me, catalog), api, true)
}

/// Make the entities of the scene net entities, numbered the same on both sides.
pub fn share(node: &Gd<Node>) -> bool {
    let mut shared = true;
    for (number, path) in [
        (1, "Hero/AbilitySystemComponent"),
        (2, "Foe/AbilitySystemComponent"),
    ] {
        let Some(component) = node.try_get_node_as::<AbilitySystemComponent>(path) else {
            return false;
        };
        shared &= gas_godot::bind_net(&component, number, None);
    }
    shared
}

/// Whether the run was asked to keep changing the world until it is stopped.
pub fn soaking() -> bool {
    let args = godot::classes::Os::singleton().get_cmdline_user_args();
    args.as_slice().iter().any(|arg| *arg == "--soak")
}
