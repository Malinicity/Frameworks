//! A server and a client talking through packets held in memory.

use crate::abilities::tasks::{Waits, waiter};
use crate::abilities::{Script, Step, ability};
use crate::attributes::fixture::{HEALTH, MANA, MAX_HEALTH};
use crate::world::fixture::{Fail, Outcome, Rig, rig_with};
use gas_core::identity::DefinitionId;
use gas_core::net::{
    Catalog, MessageKind, NetEntityId, NetNotice, NetRefusal, Packet, Role, Session, Start,
};
use gas_core::signals::{Actor, CueParams};
use gas_core::world::{
    AbilitySet, CancelReason, GrantOptions, Limits, NetExecutionPolicy, NetSecurityPolicy,
    Outcome as TaskOutcome, Payload, SyncNeeds, SyncSide, Wait,
};
use std::rc::Rc;

pub const CLIENT: i64 = 2;
pub const SERVER: i64 = 1;

pub struct End {
    pub rig: Rig,
    pub session: Session,
}

pub struct Pair {
    pub server: End,
    pub client: End,
    pub id: NetEntityId,
    /// Ability names, in the order they were given.
    pub abilities: [DefinitionId; 3],
    pub scripts: [Rc<Script>; 2],
    clock: u64,
}

/// What each end knows: a predicted ability, one the client may not start and
/// one that ends at once, all granted on both.
fn slot_of(input: u32) -> GrantOptions {
    GrantOptions {
        input_id: Some(input),
        ..GrantOptions::default()
    }
}

/// One end, its ability ids and the scripts behind them.
type Made = (End, [DefinitionId; 3], [Rc<Script>; 2]);

fn end(role: Role, peer: i64, strict: bool) -> Result<Made, Fail> {
    let mut rig = rig_with(Limits {
        entities: 4,
        abilities: 8,
        instances: 2,
        ..Limits::default()
    })?;
    let mut catalog = Catalog::default();
    catalog
        .attribute("Health", HEALTH)
        .and_then(|()| catalog.attribute("MaxHealth", MAX_HEALTH))
        .and_then(|()| catalog.attribute("Mana", MANA))
        .map_err(|_| Fail::Missing)?;
    let scripts = [Script::waiting(), Rc::new(Script::default())];
    let mut abilities = [DefinitionId::from_path("x").ok_or(Fail::Missing)?; 3];
    for (slot, (name, script, security, input)) in [
        (
            "Ability.Dash",
            &scripts[0],
            NetSecurityPolicy::ClientOrServer,
            1,
        ),
        ("Ability.Ban", &scripts[0], NetSecurityPolicy::ServerOnly, 2),
        (
            "Ability.Jab",
            &scripts[1],
            NetSecurityPolicy::ClientOrServer,
            3,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let id = catalog.register(name).map_err(|_| Fail::Missing)?;
        let mut definition = ability(script);
        definition.id = Some(id);
        definition.replicated = true;
        definition.net_security_policy = security;
        definition.net_execution_policy = NetExecutionPolicy::LocalPredicted;
        rig.give_with(definition, slot_of(input))?;
        if let Some(held) = abilities.get_mut(slot) {
            *held = id;
        }
    }
    let session = Session::new(role, peer, catalog);
    let session = if strict { session.strict() } else { session };
    Ok((End { rig, session }, abilities, scripts))
}

pub fn pair(strict: bool) -> Result<Pair, Fail> {
    let (mut server, abilities, scripts) = end(Role::Authority, SERVER, strict)?;
    let (mut client, _, _) = end(Role::Client, CLIENT, strict)?;
    let id = NetEntityId::new(7).ok_or(Fail::Missing)?;
    for held in [&mut server, &mut client] {
        let attached = held
            .session
            .attach(&mut held.rig.world, id, held.rig.actor, Some(CLIENT));
        assert!(attached);
    }
    Ok(Pair {
        server,
        client,
        id,
        abilities,
        scripts,
        clock: 0,
    })
}

impl End {
    pub fn packets(&mut self) -> Vec<Packet> {
        let mut out = Vec::new();
        self.session.take_packets(&mut out);
        out
    }

    pub fn take(&mut self, from: i64, packets: &[Packet]) -> Vec<Result<(), NetRefusal>> {
        packets
            .iter()
            .map(|packet| {
                self.session
                    .receive(&mut self.rig.world, from, &packet.bytes)
            })
            .collect()
    }

    pub fn heard(&mut self) -> Vec<NetNotice> {
        self.session.take_notices()
    }
}

impl Pair {
    /// Carry packets both ways until neither end has any.
    pub fn exchange(&mut self) {
        for _ in 0..8 {
            let out = self.client.packets();
            let back = self.server.packets();
            if out.is_empty() && back.is_empty() {
                return;
            }
            self.server.take(CLIENT, &out);
            self.client.take(SERVER, &back);
        }
    }

    /// Let `milliseconds` pass on both ends.
    pub fn wait(&mut self, milliseconds: u64) {
        self.clock += milliseconds;
        for held in [&mut self.server, &mut self.client] {
            held.session.poll(&mut held.rig.world, self.clock);
        }
    }

    pub fn snapshot(&mut self) -> bool {
        let server = &mut self.server;
        server
            .session
            .snapshot_for(&server.rig.world, self.id, CLIENT)
            .is_ok()
    }

    pub fn delta(&mut self) -> bool {
        let server = &mut self.server;
        server
            .session
            .delta_for(&server.rig.world, self.id, CLIENT)
            .is_ok()
    }

    pub fn start(&mut self, ability: usize) -> Result<Start, Fail> {
        let definition = *self.abilities.get(ability).ok_or(Fail::Missing)?;
        let client = &mut self.client;
        Ok(client.session.start(&client.rig.world, self.id, definition))
    }

    fn server_health(&mut self, value: f64) -> Outcome {
        self.server.rig.set_base(HEALTH, value)
    }
}

pub fn answered(notices: &[NetNotice]) -> Option<(bool, Option<i64>)> {
    notices.iter().find_map(|notice| match notice {
        NetNotice::ActivationAnswered { accepted, run, .. } => {
            Some((*accepted, run.map(std::num::NonZeroI64::get)))
        }
        _ => None,
    })
}

fn kinds(packets: &[Packet]) -> Vec<MessageKind> {
    packets
        .iter()
        .filter_map(|packet| gas_core::net::decode(&packet.bytes, None).ok())
        .map(|message| message.kind)
        .collect()
}

#[test]
fn state_reaches_the_owner_and_only_changes_follow() -> Outcome {
    let mut pair = pair(false)?;
    pair.server_health(60.0)?;
    let marked = pair.server.rig.tags.marked;
    pair.server.rig.world.add_tag(pair.server.rig.actor, marked);
    assert!(pair.snapshot());
    let sent = pair.server.packets();
    assert_eq!(kinds(&sent), [MessageKind::StateSnapshot]);
    pair.client.take(SERVER, &sent);
    assert_eq!(pair.client.rig.current(HEALTH)?, 60.0);
    assert!(pair.client.rig.has_tag(marked));
    let back = pair.client.packets();
    assert_eq!(kinds(&back), [MessageKind::StateAck]);
    pair.server.take(CLIENT, &back);
    // Nothing moved, so there is nothing to say.
    assert!(!pair.delta());
    pair.server_health(55.0)?;
    assert!(pair.delta());
    let sent = pair.server.packets();
    assert_eq!(kinds(&sent), [MessageKind::StateDelta]);
    pair.client.take(SERVER, &sent);
    assert_eq!(pair.client.rig.current(HEALTH)?, 55.0);
    Ok(())
}

#[test]
fn an_unacknowledged_state_is_sent_whole_again() -> Outcome {
    let mut pair = pair(false)?;
    pair.server_health(60.0)?;
    assert!(pair.snapshot());
    let lost = pair.server.packets();
    assert_eq!(lost.len(), 1);
    pair.wait(400);
    assert!(pair.server.packets().is_empty());
    pair.wait(100);
    let again = pair.server.packets();
    assert_eq!(kinds(&again), [MessageKind::StateSnapshot]);
    pair.client.take(SERVER, &again);
    assert_eq!(pair.client.rig.current(HEALTH)?, 60.0);
    // Its own copy arriving twice is acknowledged twice and applied once.
    pair.client.packets();
    pair.client.take(SERVER, &again);
    assert_eq!(kinds(&pair.client.packets()), [MessageKind::StateAck]);
    Ok(())
}

#[test]
fn a_delta_without_its_baseline_is_asked_for_again() -> Outcome {
    let mut pair = pair(false)?;
    assert!(pair.snapshot());
    pair.exchange();
    pair.server_health(70.0)?;
    assert!(pair.delta());
    let lost = pair.server.packets();
    pair.exchange();
    assert_eq!(lost.len(), 1);
    // The authority was never answered, so it cannot build on the lost one.
    pair.server_health(65.0)?;
    pair.wait(500);
    pair.exchange();
    assert_eq!(pair.client.rig.current(HEALTH)?, 70.0);
    assert!(pair.delta());
    pair.exchange();
    assert_eq!(pair.client.rig.current(HEALTH)?, 65.0);
    // A client that forgets where it stands asks for the whole state.
    let client = &mut pair.client;
    assert!(client.session.request_reconciliation(pair.id));
    let asked = client.packets();
    assert_eq!(kinds(&asked), [MessageKind::StateResync]);
    pair.server.take(CLIENT, &asked);
    assert_eq!(kinds(&pair.server.packets()), [MessageKind::StateSnapshot]);
    Ok(())
}

#[test]
fn a_confirmed_prediction_stands() -> Outcome {
    let mut pair = pair(false)?;
    assert_eq!(pair.start(0)?, Start::PredictAndAsk);
    let client = &mut pair.client;
    client
        .session
        .predict_cost(&mut client.rig.world, pair.id, MANA, 20.0)
        .map_err(|_| Fail::Missing)?;
    pair.exchange();
    let asked = pair.server.heard();
    assert!(asked.iter().any(|notice| matches!(
        notice,
        NetNotice::ActivationRequested { definition, .. } if *definition == pair.abilities[0]
    )));
    assert_eq!(answered(&pair.client.heard()), Some((true, Some(1))));
    assert_eq!(pair.client.rig.base(MANA)?, 30.0);
    Ok(())
}

#[test]
fn a_refused_prediction_is_reversed() -> Outcome {
    let mut pair = pair(false)?;
    assert_eq!(pair.start(1)?, Start::PredictAndAsk);
    let client = &mut pair.client;
    let marked = client.rig.tags.marked;
    client
        .session
        .predict_cost(&mut client.rig.world, pair.id, MANA, 20.0)
        .and_then(|()| {
            client
                .session
                .predict_cost(&mut client.rig.world, pair.id, MANA, 5.0)
        })
        .and_then(|()| {
            client
                .session
                .predict_tag(&mut client.rig.world, pair.id, marked, 2)
        })
        .map_err(|_| Fail::Missing)?;
    assert_eq!(client.rig.base(MANA)?, 25.0);
    pair.exchange();
    assert_eq!(answered(&pair.client.heard()), Some((false, Some(1))));
    assert_eq!(pair.client.rig.base(MANA)?, 50.0);
    assert!(!pair.client.rig.has_tag(marked));
    assert!(pair.server.heard().iter().any(|notice| matches!(
        notice,
        NetNotice::Refused {
            reason: NetRefusal::Policy,
            ..
        }
    )));
    Ok(())
}

#[test]
fn a_strict_authority_runs_each_request_once() -> Outcome {
    let mut pair = pair(true)?;
    assert_eq!(pair.start(2)?, Start::PredictAndAsk);
    let asked = pair.client.packets();
    let jab = &pair.scripts[1];
    assert_eq!(jab.told(Step::Activated), 0);
    pair.server.take(CLIENT, &asked);
    let jab = &pair.scripts[1];
    assert_eq!(jab.told(Step::Activated), 1);
    let answers = pair.server.packets();
    assert_eq!(
        kinds(&answers),
        [
            MessageKind::ActivationConfirm,
            MessageKind::ActivationFinished
        ]
    );
    // Asked again, it answers again and does not run again.
    pair.wait(500);
    let again = pair.client.packets();
    assert_eq!(kinds(&again), [MessageKind::ActivationRequest]);
    pair.server.take(CLIENT, &again);
    assert_eq!(pair.scripts[1].told(Step::Activated), 1);
    assert_eq!(kinds(&pair.server.packets()), kinds(&answers));
    pair.client.take(SERVER, &answers);
    let heard = pair.client.heard();
    assert_eq!(answered(&heard), Some((true, Some(1))));
    assert!(heard.iter().any(|notice| matches!(
        notice,
        NetNotice::ActivationTerminal {
            succeeded: true,
            ..
        }
    )));
    Ok(())
}

#[test]
fn a_strict_run_reports_its_end_when_it_happens() -> Outcome {
    let mut pair = pair(true)?;
    pair.start(0)?;
    pair.exchange();
    assert_eq!(answered(&pair.client.heard()), Some((true, Some(1))));
    let world = &mut pair.server.rig.world;
    world.cancel_all_abilities(pair.server.rig.actor);
    pair.wait(100);
    pair.exchange();
    assert!(pair.client.heard().iter().any(|notice| matches!(
        notice,
        NetNotice::ActivationTerminal {
            succeeded: false,
            ..
        }
    )));
    Ok(())
}

#[test]
fn an_unanswered_strict_request_times_out_and_is_reversed() -> Outcome {
    let mut pair = pair(true)?;
    pair.start(0)?;
    let client = &mut pair.client;
    client
        .session
        .predict_cost(&mut client.rig.world, pair.id, MANA, 20.0)
        .map_err(|_| Fail::Missing)?;
    assert_eq!(client.packets().len(), 1);
    pair.wait(500);
    assert_eq!(
        kinds(&pair.client.packets()),
        [MessageKind::ActivationRequest]
    );
    pair.wait(10_000);
    let heard = pair.client.heard();
    assert!(
        heard
            .iter()
            .any(|notice| matches!(notice, NetNotice::ActivationTimedOut { .. }))
    );
    assert_eq!(answered(&heard), Some((false, None)));
    assert_eq!(pair.client.rig.base(MANA)?, 50.0);
    Ok(())
}

#[test]
fn requests_for_what_is_not_yours_or_arrives_twice_are_refused() -> Outcome {
    let mut pair = pair(false)?;
    pair.start(0)?;
    let asked = pair.client.packets();
    // Another peer cannot speak for this entity.
    assert_eq!(pair.server.take(3, &asked), [Err(NetRefusal::PeerMismatch)]);
    assert_eq!(pair.server.take(CLIENT, &asked), [Ok(())]);
    assert_eq!(
        pair.server.take(CLIENT, &asked),
        [Err(NetRefusal::AlreadyApplied)]
    );
    // And a client does not take requests.
    assert_eq!(
        pair.client.take(SERVER, &asked),
        [Err(NetRefusal::WrongDirection)]
    );
    Ok(())
}

#[test]
fn a_direct_input_runs_the_ability_on_the_authority() -> Outcome {
    let mut pair = pair(false)?;
    let actor = pair.server.rig.actor;
    let world = &mut pair.server.rig.world;
    let handle = world.abilities(actor).nth(2).ok_or(Fail::Missing)?;
    world
        .remove_ability(handle, Default::default())
        .map_err(|_| Fail::Missing)?;
    let mut definition = ability(&pair.scripts[1]);
    definition.id = Some(pair.abilities[2]);
    definition.replicate_input_directly = true;
    world
        .grant(actor, &Rc::new(definition), slot_of(3))
        .map_err(|_| Fail::Missing)?;
    let jab = pair.abilities[2];
    pair.client
        .session
        .send_input(pair.id, jab, 3, true)
        .map_err(|_| Fail::Missing)?;
    pair.exchange();
    assert_eq!(pair.scripts[1].told(Step::Pressed), 1);
    // A slot nothing holds is refused.
    pair.client
        .session
        .send_input(pair.id, jab, 9, true)
        .map_err(|_| Fail::Missing)?;
    let asked = pair.client.packets();
    assert_eq!(pair.server.take(CLIENT, &asked), [Err(NetRefusal::Policy)]);
    Ok(())
}

#[test]
fn a_remote_event_needs_to_be_allowed() -> Outcome {
    let mut pair = pair(false)?;
    let marked = pair.client.rig.tags.marked;
    let event = gas_core::signals::EventData::new(marked);
    let client = &mut pair.client;
    client
        .session
        .send_event(&client.rig.world, pair.id, &event)
        .map_err(|_| Fail::Missing)?;
    let asked = pair.client.packets();
    assert_eq!(pair.server.take(CLIENT, &asked), [Err(NetRefusal::Policy)]);
    assert!(pair.server.session.allow_remote_event("State.Marked", 4.0));
    let client = &mut pair.client;
    client
        .session
        .send_event(&client.rig.world, pair.id, &event)
        .map_err(|_| Fail::Missing)?;
    pair.server.rig.heard.0.borrow_mut().clear();
    pair.exchange();
    let got = pair.server.rig.heard.count(|notice| {
        matches!(
            notice,
            gas_core::world::Notice::GameplayEvent(event) if event.magnitude == 4.0
        )
    });
    assert_eq!(got, 1);
    Ok(())
}

#[test]
fn an_atomic_batch_is_taken_whole() -> Outcome {
    let mut pair = pair(false)?;
    let dash = pair.abilities[0];
    for atomic in [true, false] {
        let session = &mut pair.server.session;
        session.begin_batch(atomic);
        assert_eq!(session.grant(pair.id, dash), Ok(()));
        assert_eq!(session.revoke(pair.id, dash), Ok(()));
        assert_eq!(session.end_batch(), Ok(()));
        let sent = pair.server.packets();
        assert_eq!(kinds(&sent), [MessageKind::Batch]);
        let taken = pair.client.take(SERVER, &sent);
        let told = pair
            .client
            .heard()
            .iter()
            .filter(|notice| {
                matches!(
                    notice,
                    NetNotice::Granted { .. } | NetNotice::Revoked { .. }
                )
            })
            .count();
        // Only states can be applied together, so the atomic one is refused.
        if atomic {
            assert_eq!(taken, [Err(NetRefusal::BatchMemberRefused)]);
            assert_eq!(told, 0);
        } else {
            assert_eq!(taken, [Ok(())]);
            assert_eq!(told, 2);
        }
    }
    Ok(())
}

#[test]
fn a_prediction_needs_a_request_in_flight() -> Outcome {
    let mut pair = pair(false)?;
    let client = &mut pair.client;
    assert_eq!(
        client
            .session
            .predict_cost(&mut client.rig.world, pair.id, MANA, 20.0),
        Err(NetRefusal::Policy)
    );
    assert_eq!(client.rig.base(MANA)?, 50.0);
    Ok(())
}

#[test]
fn a_cue_reaches_the_clients_with_its_parameters() -> Outcome {
    let mut pair = pair(false)?;
    let actor = pair.server.rig.actor;
    let tag = pair.server.rig.tags.burning;
    let mut params = CueParams::new(tag);
    params.instigator = Some(Actor::Entity(actor));
    params.target = Some(actor);
    params.raw_magnitude = 3.0;
    params.stack_count = 2;
    params.source_tags = vec![pair.server.rig.tags.marked];
    pair.server
        .session
        .send_cue(&pair.server.rig.world, pair.id, &params)
        .map_err(|_| Fail::Missing)?;
    let sent = pair.server.packets();
    pair.client.take(SERVER, &sent);
    let heard = pair.client.heard();
    let wire = heard
        .iter()
        .find_map(|notice| match notice {
            NetNotice::Cue { cue, .. } => Some(cue),
            _ => None,
        })
        .ok_or(Fail::Missing)?;
    let read = pair
        .client
        .session
        .cue_params(&pair.client.rig.world, wire)
        .ok_or(Fail::Missing)?;
    let own = pair.client.rig.actor;
    assert_eq!(read.tag, pair.client.rig.tags.burning);
    assert_eq!(read.instigator, Some(Actor::Entity(own)));
    assert_eq!(read.target, Some(own));
    assert_eq!((read.magnitude, read.stack_count), (3.0, 2));
    assert_eq!(read.source_tags, [pair.client.rig.tags.marked]);
    // A client does not tell cues.
    let refused = pair
        .client
        .session
        .send_cue(&pair.client.rig.world, pair.id, &params);
    assert_eq!(refused, Err(NetRefusal::Policy));
    Ok(())
}

#[test]
fn a_sync_point_waits_for_the_ends_it_names() -> Outcome {
    let mut pair = pair(false)?;
    assert_eq!(pair.start(0)?, Start::PredictAndAsk);
    let key = pair.client.session.prediction_key(pair.id);
    assert!(key.is_some());
    // The authority's answer is the server arriving.
    let waits = Waits::of(vec![Wait::Sync {
        needs: SyncNeeds::Both,
        give_up_after: 0.0,
        key,
    }]);
    let client = &mut pair.client.rig;
    let handle = client.give(waiter(&waits))?;
    client.start(handle)?;
    let task = waits.first().ok_or(Fail::Missing)?;
    pair.client.rig.world.sync_arrive(task, SyncSide::Client);
    assert!(waits.last().is_none());
    pair.exchange();
    assert!(matches!(
        waits.last(),
        Some((TaskOutcome::Succeeded, Payload::Synced { timed_out: false }))
    ));
    Ok(())
}

#[test]
fn a_sync_point_is_cancelled_by_a_refusal_and_ends_when_late() -> Outcome {
    let mut pair = pair(false)?;
    assert_eq!(pair.start(1)?, Start::PredictAndAsk);
    let key = pair.client.session.prediction_key(pair.id);
    let refused = Waits::of(vec![Wait::Sync {
        needs: SyncNeeds::Server,
        give_up_after: 0.0,
        key,
    }]);
    let late = Waits::of(vec![Wait::Sync {
        needs: SyncNeeds::Server,
        give_up_after: 1.0,
        key: None,
    }]);
    for waits in [&refused, &late] {
        let client = &mut pair.client.rig;
        let handle = client.give(waiter(waits))?;
        client.start(handle)?;
    }
    // The server does not let a client start this one.
    pair.exchange();
    assert!(matches!(
        refused.last(),
        Some((TaskOutcome::Cancelled(CancelReason::Aborted), _))
    ));
    let actor = pair.client.rig.actor;
    assert!(pair.client.rig.world.advance(actor, 1.0, None));
    assert!(matches!(
        late.last(),
        Some((TaskOutcome::Succeeded, Payload::Synced { timed_out: true }))
    ));
    Ok(())
}

#[test]
fn only_the_authority_grants_a_loadout() -> Outcome {
    let mut pair = pair(false)?;
    let set = AbilitySet::default();
    let client = &mut pair.client;
    let refused = client
        .session
        .grant_set(&mut client.rig.world, pair.id, &set, 1.0);
    assert_eq!(refused.err(), Some(NetRefusal::Policy));
    let server = &mut pair.server;
    let given = server
        .session
        .grant_set(&mut server.rig.world, pair.id, &set, 1.0);
    assert!(given.is_ok());
    Ok(())
}
