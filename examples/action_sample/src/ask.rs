//! The Rust control of the network asked from a graph: the same asks,
//! made with the session of a Rust game over the same wire.

use crate::network::{self, Part};
use crate::rules::MANA;
use crate::{read, say};
use gas_core::identity::{DefinitionId, EntityId};
use gas_core::net::{NetEntityId, NetNotice, Start};
use gas_core::world::{ActivationContext, GrantOptions};
use gas_godot::{
    AbilitySystemComponent, bind_net, library, take_net_notices, with_net, with_world,
};
use godot::classes::{INode, Node};
use godot::prelude::*;

const HERO: &str = "Hero/AbilitySystemComponent";
const FOE: &str = "Foe/AbilitySystemComponent";
/// What the replica asks for, one after the answer to the other: its own, and
/// one only the authority may start.
const ASKS: [&str; 2] = ["Rally", "Decree"];
const AUTHORITY: i32 = 1;
/// Seconds a replica leaves the handshake of the session before it asks.
const SETTLE: f64 = 1.0;

/// With `authority` it serves the scene and runs what the core agreed to;
/// without it, it joins and asks.
#[derive(GodotClass)]
#[class(init, base=Node)]
struct NetControl {
    #[export]
    authority: bool,
    owner: i32,
    joined: f64,
    asked: u8,
    answers: u8,
    /// Seconds since the last answer, for the state it speaks of to arrive.
    after: f64,
    base: Base<Node>,
}

impl NetControl {
    fn component(&self, path: &str) -> Option<Gd<AbilitySystemComponent>> {
        self.base().try_get_node_as(path)
    }

    fn entity(&self, path: &str) -> Option<EntityId> {
        self.component(path)?.bind().entity()
    }

    fn grant(&self, path: &str, ability: &str) -> Option<DefinitionId> {
        let entity = self.entity(path)?;
        let definition = library()?.find_ability(ability)?.clone();
        let granted = with_world(|world| world.grant(entity, &definition, GrantOptions::default()));
        granted.ok()?.ok()?;
        definition.id
    }

    fn peers(&self) -> Vec<i32> {
        let api = self.base().get_multiplayer();
        api.map_or_else(Vec::new, |api| api.get_peers().to_vec())
    }

    fn serve(&mut self) {
        if let Some(peer) = self.peers().last().copied()
            && peer != self.owner
            && let Some(hero) = self.component(HERO)
            && bind_net(&hero, 1, Some(i64::from(peer)))
        {
            self.owner = peer;
            say("PEER");
        }
        for notice in take_net_notices() {
            if let NetNotice::ActivationRequested { definition, .. } = notice {
                say("ASKED");
                self.run(definition);
            }
        }
    }

    fn run(&self, definition: DefinitionId) {
        let Some(hero) = self.entity(HERO) else {
            return;
        };
        let ran = with_world(|world| {
            let held = world.abilities(hero).find(|handle| {
                let granted = world.ability(*handle);
                granted.is_some_and(|ability| ability.definition.id == Some(definition))
            });
            held.is_some_and(|handle| {
                world
                    .try_activate(handle, ActivationContext::default())
                    .is_ok()
            })
        });
        say(if ran.is_ok_and(|ran| ran) {
            "RAN"
        } else {
            "FAILED"
        });
    }

    fn ask(&self, ability: &str) {
        let definition = self.grant(HERO, ability);
        let decided = with_net(|session, world| {
            let (Some(id), Some(definition)) = (NetEntityId::new(1), definition) else {
                return Start::Refused;
            };
            session.start(world, id, definition)
        });
        say(match decided {
            Some(Start::RunNow) => "run",
            Some(Start::PredictAndAsk) => "predict",
            Some(Start::AskAndWait) => "wait",
            Some(Start::Refused) | None => "refused",
        });
    }

    fn follow(&mut self, delta: f64) {
        if self.peers().contains(&AUTHORITY) && self.joined < SETTLE {
            self.joined += delta;
        }
        if self.joined >= SETTLE
            && self.asked == self.answers
            && let Some(ability) = ASKS.get(usize::from(self.asked))
        {
            self.asked += 1;
            self.ask(ability);
        }
        for notice in take_net_notices() {
            if let NetNotice::ActivationAnswered { accepted, .. } = notice {
                say(if accepted { "true" } else { "false" });
                self.answers += 1;
            }
        }
        if usize::from(self.answers) == ASKS.len() && self.after < SETTLE {
            self.after += delta;
            if self.after >= SETTLE
                && let Some(mana) = self.entity(HERO).and_then(|hero| read(hero, MANA))
            {
                godot::global::print(&[mana.to_variant()]);
            }
        }
    }
}

#[godot_api]
impl INode for NetControl {
    fn ready(&mut self) {
        let node = self.base().clone().upcast::<Node>();
        let part = if self.authority {
            Part::Host
        } else {
            Part::Join
        };
        let up = network::open(&node, part) && network::share(&node);
        if self.authority {
            for (path, ability) in [(HERO, "Rally"), (HERO, "Decree"), (FOE, "Rally")] {
                self.grant(path, ability);
            }
            say(if up { "HOSTING" } else { "NO PORT" });
        } else if !up {
            say("NO HOST");
        }
    }

    fn process(&mut self, delta: f64) {
        if self.authority {
            self.serve();
        } else {
            self.follow(delta);
        }
    }
}
