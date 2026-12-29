//! The networked half: an authority and a replica of the same library, each
//! with both sides. The replica asks for the abilities of each side on the same
//! frame, the authority runs what it is asked, and each end compares what its
//! two heroes were told. Frames are not written: arrival decides them.

use super::{HERO, Twin, say};
use gas_core::net::{NetEntityId, Start};
use gas_core::world::{ActivationContext, World};
use gas_godot::{AbilitySystemComponent, GasGrant, with_net, with_world};
use godot::prelude::*;

const PORT: i64 = 27_133;
/// The frames the replica lets pass once joined, and after asking.
const SETTLE: u32 = 10;
const HEARD: u32 = 120;

#[derive(Default)]
pub(super) struct Net {
    joined: Option<i64>,
    /// The frame the replica joined or the authority was first asked.
    since: u32,
    asked: bool,
    requests: u32,
}

impl Twin {
    fn component(&self, side: &str) -> Option<Gd<AbilitySystemComponent>> {
        let path = format!("{side}/Hero/AbilitySystemComponent");
        self.base().try_get_node_as::<AbilitySystemComponent>(&path)
    }

    /// Grant both sides what they ask for and join or serve the network.
    pub(super) fn open(&mut self) {
        self.grant("Rally");
        self.grant("Decree");
        let authority = self.mode == 1;
        let (Some(graph), Some(code)) = (self.component("Graph"), self.component("Code")) else {
            self.note("net components", false);
            return;
        };
        for (at, component) in [&graph, &code].into_iter().enumerate() {
            let this = self.to_gd();
            component
                .signals()
                .network_peer_joined()
                .connect_other(&this, Self::met);
            component
                .signals()
                .activation_requested()
                .connect_other(&this, Self::requested);
            let side = if at == 0 { "Graph" } else { "Code" };
            component.signals().activation_answered().connect_other(
                &this,
                move |twin: &mut Self, accepted| {
                    twin.answered(side, accepted);
                },
            );
        }
        let opened = if authority {
            graph.bind().host_network(PORT)
        } else {
            graph.bind().join_network("127.0.0.1".into(), PORT)
        };
        let shared = graph.bind().share_on_network(1, 0) && code.bind().share_on_network(2, 0);
        self.note("network opens", opened && shared);
        if authority {
            say("HOSTING");
        }
    }

    fn met(&mut self, peer: i64) {
        self.net.joined = Some(peer);
        self.net.since = self.frame;
        if self.mode == 1
            && let (Some(graph), Some(code)) = (self.component("Graph"), self.component("Code"))
        {
            graph.bind().share_on_network(1, peer);
            code.bind().share_on_network(2, peer);
        }
    }

    /// The authority runs what the replica asked for.
    fn requested(&mut self, grant: Gd<GasGrant>) {
        let handle = grant.bind().handle();
        for side in ["Graph", "Code"] {
            let Some(component) = self.component(side) else {
                continue;
            };
            if component.bind().entity() == Some(handle.entity()) {
                component.bind().try_activate_grant(grant.clone());
            }
        }
        if self.net.requests == 0 {
            self.net.since = self.frame;
        }
        self.net.requests += 1;
        say("ASKED");
    }

    fn answered(&mut self, side: &str, accepted: bool) {
        let at = usize::from(side != "Graph");
        if let Some(side) = self.sides.get(at) {
            side.told(HERO, format!("0 answered {accepted}"));
        }
    }

    /// Ask for each ability of each side as a game does from a replica.
    fn ask(&mut self, name: &'static str) {
        for at in 0..self.sides.len() {
            let Some(side) = self.sides.get(at) else {
                continue;
            };
            let found = side
                .handles
                .get(name)
                .copied()
                .zip(side.definitions.get(name));
            let id = found.and_then(|(handle, definition)| Some((handle, definition.id?)));
            let entity = NetEntityId::new(at as i64 + 1);
            let decided = id.zip(entity).and_then(|((handle, id), entity)| {
                let decided = with_net(|session, world| session.start(world, entity, id))?;
                if decided == Start::PredictAndAsk {
                    let run = world_run(handle);
                    return Some(format!("{decided:?} {run}"));
                }
                Some(format!("{decided:?}"))
            });
            let said = match decided {
                Some(said) => said,
                None => String::from("not asked"),
            };
            side.told(HERO, format!("0 ask {name}: {said}"));
        }
    }

    pub(super) fn carried(&mut self) {
        if self.mode == 1 {
            // Both runs of Rally have ended well before this.
            if self.net.requests >= 2 && self.frame == self.net.since + HEARD / 2 {
                self.close("on the authority");
                say("HOST DONE");
            }
            return;
        }
        if self.net.joined.is_none() {
            return;
        }
        if !self.net.asked && self.frame >= self.net.since + SETTLE {
            self.net.asked = true;
            self.ask("Rally");
            self.ask("Decree");
        }
        if self.frame == self.net.since + SETTLE + HEARD {
            self.check_answers();
            self.close("on the replica");
            say(if self.failed { "FAILED" } else { "PASSED" });
            self.base().get_tree().quit();
        }
    }

    fn check_answers(&mut self) {
        self.count("predicted_is_accepted", "answered true", 1);
        self.count("server_only_is_refused", "ask Decree: Refused", 1);
        // What the authority did reached the replica: hurt and then mended.
        self.check("replicated_health", HERO, "Health", 105.0);
    }
}

fn world_run(handle: gas_core::identity::AbilityHandle) -> String {
    let ran = with_world(|world: &mut World| {
        let tried = world.try_activate(handle, ActivationContext::default());
        format!("{:?}", tried.map(|_| ()))
    });
    match ran {
        Ok(ran) => ran,
        Err(_) => String::from("no world"),
    }
}
