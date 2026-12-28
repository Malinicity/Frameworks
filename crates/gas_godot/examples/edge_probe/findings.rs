//! What the adapter owes a game that already has things of its own: two grants
//! of one ability, a network, a mistyped page and a timer of its own.

use crate::{EVENT, EdgeProbe};
use gas_core::net::{Role, Session};
use gas_godot::{
    CueArgs, CueLibrary, CueNotify, GasOverlay, close_net, library, open_net, recent_net_traffic,
};
use godot::classes::notify::ControlNotification;
use godot::classes::{ENetMultiplayerPeer, OfflineMultiplayerPeer, SceneMultiplayer};
use godot::global::Error;
use godot::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

const GAME_PORT: i32 = 47_621;
const FIRST_PORT: i64 = 47_622;
const SECOND_PORT: i64 = 47_623;

impl EdgeProbe {
    pub(crate) fn granted_twice(&mut self) -> bool {
        let Some((component, _)) = self.component() else {
            return false;
        };
        let name = || StringName::from("Local");
        let both = component.bind().grant_ability(name()) && component.bind().grant_ability(name());
        let held = component.bind().has_ability(name());
        let grants = component.bind().ability_grants(name());
        let kept = grants.len() == 2;
        let Some(second) = grants.get(1) else {
            return false;
        };
        // By name is the first grant, as "by class" is in the original.
        let removed = component.bind().remove_ability(name());
        let left = component.bind().ability_grants(name());
        let first_went = left.len() == 1
            && left
                .get(0)
                .is_some_and(|grant| grant.bind().number() == second.bind().number());
        let acted = component.bind().grant_ability(name())
            && component.bind().can_activate_ability(name())
            && component.bind().try_activate_ability(name());
        both && held && kept && removed && first_went && acted
    }

    pub(crate) fn games_network_kept(&mut self) -> bool {
        let Some((component, _)) = self.component() else {
            return false;
        };
        let mut api = self.base().get_tree().get_multiplayer();
        let mut games = ENetMultiplayerPeer::new_gd();
        if games.create_server(GAME_PORT) != Error::OK {
            return false;
        }
        api.set_multiplayer_peer(&games);
        let same_api = |probe: &EdgeProbe| probe.base().get_tree().get_multiplayer().instance_id();
        let before = api.instance_id();
        let join = || {
            let address = GString::from("127.0.0.1");
            component.bind().join_network(address, FIRST_PORT)
        };
        let refused = !component.bind().host_network(FIRST_PORT)
            && !join()
            && same_api(self) == before
            && api.get_multiplayer_peer().map(|peer| peer.instance_id())
                == Some(games.instance_id());
        close_net();
        games.close();
        api.set_multiplayer_peer(&OfflineMultiplayerPeer::new_gd());
        let hosted = component.bind().host_network(FIRST_PORT) && same_api(self) == before;
        component.bind().close_network();
        // What this adapter left there is its own to replace.
        let again = component.bind().host_network(SECOND_PORT);
        component.bind().close_network();
        let mut now = self.base().get_tree().get_multiplayer();
        now.set_multiplayer_peer(&OfflineMultiplayerPeer::new_gd());
        let joined = join();
        component.bind().close_network();
        let mut now = self.base().get_tree().get_multiplayer();
        now.set_multiplayer_peer(&OfflineMultiplayerPeer::new_gd());
        refused && hosted && again && joined
    }

    /// A packet is heard on a frame of the tree, with no component to carry it.
    pub(crate) fn pumped_alone(&mut self) -> bool {
        let Some(catalog) = library().map(|held| held.catalog().clone()) else {
            return false;
        };
        let mut api = SceneMultiplayer::new_gd();
        let session = Session::new(Role::Authority, 1, catalog);
        if !open_net(session, api.clone(), false) {
            return false;
        }
        let bytes = PackedByteArray::from(EVENT.as_bytes());
        api.emit_signal("peer_packet", &[2.to_variant(), bytes.to_variant()]);
        let mut tree = self.base().get_tree();
        tree.emit_signal("process_frame", &[]);
        let heard = !recent_net_traffic().is_empty();
        close_net();
        heard
    }

    pub(crate) fn unknown_page(&mut self) -> bool {
        if self.component().is_none() {
            return false;
        }
        let mut overlay = GasOverlay::new_alloc();
        overlay.set("page", &"atributes".to_variant());
        self.base_mut().add_child(&overlay);
        overlay.notify(ControlNotification::PROCESS);
        let said = overlay.get_text().to_string();
        overlay.free();
        said.contains("no page is named 'atributes'") && said.contains("attributes, effects")
    }

    /// Arguments made by hand hold what the core gives a cue on a target, and
    /// none are made for a tag that is not declared.
    pub(crate) fn cue_arguments(&mut self) -> bool {
        let Some((component, _)) = self.component() else {
            return false;
        };
        let target: Gd<Node> = component.upcast();
        let undeclared = StringName::from("Cue.Undeclared");
        let refused = CueLibrary::make_args(undeclared, Some(target.clone()), 2.0).is_none();
        let tag = StringName::from(EVENT);
        let Some(args) = CueLibrary::make_args(tag.clone(), Some(target.clone()), 2.0) else {
            return false;
        };
        let held = args.bind();
        let told = held.cue_tag == tag && held.matched_cue_tag == tag;
        let on = held.instigator.as_ref() == Some(&target) && held.target.as_ref() == Some(&target);
        let sized =
            held.magnitude == 2.0 && held.raw_magnitude == 2.0 && held.normalized_magnitude == 1.0;
        refused && told && on && sized && held.stack_count == 1 && !held.has_location
    }

    /// A cue with no delay ends by itself; one freed first is left alone.
    pub(crate) fn cue_timer_is_private(&mut self) -> bool {
        let mut made = || {
            let mut cue = CueNotify::new_alloc();
            cue.bind_mut().destroy_delay = 0.0;
            self.base_mut().add_child(&cue);
            cue
        };
        let (mut kept, mut freed) = (made(), made());
        let ended = Rc::new(Cell::new(false));
        let heard = Rc::clone(&ended);
        kept.signals()
            .cue_finished()
            .connect(move |_, _| heard.set(true));
        kept.bind_mut().execute_cue(CueArgs::new_gd());
        freed.bind_mut().execute_cue(CueArgs::new_gd());
        freed.free();
        self.cue_ended = Some(ended);
        !kept.has_method("auto_destroy_elapsed")
    }
}
