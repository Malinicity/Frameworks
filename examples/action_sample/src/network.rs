//! The same story over a real wire: one process is the authority and runs it,
//! the other joins and must end up seeing what the authority did.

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

/// Open the wire and the session of this process. Whether both are up.
pub fn open(node: &Gd<Node>, part: Part) -> bool {
    let mut peer = ENetMultiplayerPeer::new_gd();
    let started = match part {
        Part::Host => peer.create_server(PORT),
        _ => peer.create_client(ADDRESS, PORT),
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
