//! What code of the game asks of the network while the network is at work.

use crate::{EVENT, EdgeProbe};
use gas_core::net::{Body, EventWire, Message, MessageKind, NetEntityId, Role, Session, encode};
use gas_godot::{AbilitySystemComponent, bind_net, close_net, library, open_net, with_net};
use godot::classes::SceneMultiplayer;
use godot::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

const NET_ID: i64 = 7;

type Answers = Rc<RefCell<Vec<String>>>;

/// What the case of the packets has to find a frame later.
pub(crate) struct Awaited {
    events: Answers,
}

fn session(role: Role) -> Option<Session> {
    let peer = if role == Role::Authority { 1 } else { 2 };
    let catalog = library()?.catalog().clone();
    Some(Session::new(role, peer, catalog))
}

fn open(role: Role) -> bool {
    session(role).is_some_and(|session| open_net(session, SceneMultiplayer::new_gd(), false))
}

/// Ask to activate `name`, granting it first.
fn asker(
    component: &Gd<AbilitySystemComponent>,
    name: &str,
) -> Option<impl Fn() -> String + use<>> {
    let grant = component.bind().grant_ability_ref(name.into())?;
    let component = component.clone();
    Some(move || {
        component
            .bind()
            .request_activation(grant.clone())
            .to_string()
    })
}

impl EdgeProbe {
    /// A handler told while the network is out asks for abilities: only what
    /// is local, or of an entity the network does not know, runs here.
    pub(crate) fn asked_at_work(&mut self) -> bool {
        let (Some((bound, entity)), Some((loose, _))) = (self.component(), self.component()) else {
            return false;
        };
        if !open(Role::Client) || !bind_net(&bound, NET_ID, None) {
            return false;
        }
        let asked = [
            asker(&bound, "Guarded"),
            asker(&bound, "Guessed"),
            asker(&bound, "Local"),
            asker(&loose, "Guarded"),
        ];
        let answers: Answers = Answers::default();
        let log = Rc::clone(&answers);
        bound.signals().tag_added().connect(move |_| {
            let said = asked.iter().flatten().map(|ask| ask());
            log.borrow_mut().extend(said);
        });
        with_net(|_, world| {
            if let Some(tag) = world.table().find(EVENT) {
                world.add_tag(entity, tag);
            }
        });
        close_net();
        *answers.borrow() == ["refused", "refused", "run", "run"]
    }

    pub(crate) fn opened_at_work(&mut self) -> bool {
        let Some((component, _)) = self.component() else {
            return false;
        };
        if !open(Role::Client) {
            return false;
        }
        let second = with_net(|_, _| open(Role::Client));
        let mut node = component.clone();
        let joined = with_net(|_, _| {
            let address = "127.0.0.1".to_variant();
            node.call("join_network", &[address, 47_613.to_variant()])
        });
        let refused = second == Some(false) && joined == Some(false.to_variant());
        with_net(|_, _| close_net());
        let closed = with_net(|_, _| ()).is_none();
        close_net();
        let reopened = open(Role::Client)
            && with_net(|_, _| {
                close_net();
                open(Role::Authority)
            }) == Some(true);
        let kept = with_net(|session, _| session.is_authority()) == Some(true);
        close_net();
        refused && closed && reopened && kept
    }

    /// Two packets arrive and the handler of the first closes the network.
    pub(crate) fn packets(&mut self) -> bool {
        let Some((component, _)) = self.component() else {
            return false;
        };
        let (Some(mut session), mut api) = (session(Role::Client), SceneMultiplayer::new_gd())
        else {
            return false;
        };
        session.allow_remote_event(EVENT, 1.0);
        if !open_net(session, api.clone(), false) || !bind_net(&component, NET_ID, None) {
            return false;
        }
        let Some(ask) = asker(&component, "Guarded") else {
            return false;
        };
        let events: Answers = Answers::default();
        let log = Rc::clone(&events);
        component
            .signals()
            .gameplay_event_received()
            .connect(move |_| {
                log.borrow_mut().push(ask());
                close_net();
            });
        for sequence in [1, 2] {
            let Some(entity) = NetEntityId::new(NET_ID) else {
                return false;
            };
            let mut message = Message::new(MessageKind::GameplayEvent, entity);
            message.body = Body::Event(EventWire::new(EVENT.into()));
            message.sequence = sequence;
            let mut bytes = Vec::new();
            if encode(&message, None, &mut bytes).is_err() {
                return false;
            }
            let packet = PackedByteArray::from(bytes.as_slice());
            api.emit_signal("peer_packet", &[1_i64.to_variant(), packet.to_variant()]);
        }
        self.awaited = Some(Awaited { events });
        true
    }

    pub(crate) fn packets_heard(&self, awaited: Awaited) -> bool {
        let closed = with_net(|_, _| ()).is_none();
        close_net();
        closed && *awaited.events.borrow() == ["refused"]
    }
}
