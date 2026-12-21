//! Asking to activate, answering, and the runs a strict authority keeps.

use super::{AUTHORITY_PEER, Session};
use crate::identity::{AbilityHandle, ActivationId, DefinitionId, EntityId};
use crate::net::{
    Message, MessageKind, NetEntityId, NetNotice, NetRefusal, PeerId, PredictionKey, Start,
    accepts_remote_start, honours_request, start_for,
};
use crate::world::{
    ActivationContext, Listener, NetExecutionPolicy, NetSecurityPolicy, Notice, World,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::num::NonZeroI64;
use std::rc::Rc;

pub(super) const MAX_REQUEST_PEERS: usize = 256;
/// How far behind the newest a request may still be answered.
const REQUEST_WINDOW: i64 = 1024;

/// Activations that ended since the session last looked.
#[derive(Debug, Default)]
pub(super) struct Ends(RefCell<Vec<(ActivationId, bool)>>);

impl Listener for Ends {
    fn notify(&self, _: &mut World, _: EntityId, notice: &Notice) {
        if let Notice::AbilityEnded {
            activation,
            cancelled,
            ..
        } = notice
        {
            self.0.borrow_mut().push((*activation, *cancelled));
        }
    }
}

/// What a strict authority did with one request.
#[derive(Clone, Copy, Debug)]
struct Outcome {
    entity: NetEntityId,
    definition: DefinitionId,
    run: NonZeroI64,
    accepted: bool,
    activation: Option<ActivationId>,
    /// How it ended, once it has.
    succeeded: Option<bool>,
}

#[derive(Debug, Default)]
pub(super) struct PeerRequests {
    highest: i64,
    outcomes: BTreeMap<i64, Outcome>,
}

/// What the network needs to know about an ability on an entity.
pub(super) struct Facts {
    pub execution: NetExecutionPolicy,
    pub security: NetSecurityPolicy,
    pub replicates_input: bool,
    pub input: Option<u32>,
}

/// From the grant, or from the definition when there is no grant yet.
pub(super) fn facts(world: &World, entity: EntityId, id: DefinitionId) -> Option<Facts> {
    let granted = world
        .abilities(entity)
        .filter_map(|handle| world.ability(handle))
        .find(|held| held.definition.id == Some(id) && !held.pending_remove);
    let input = granted.as_ref().and_then(|held| held.input_id);
    let definition = match granted {
        Some(held) => Rc::clone(held.definition),
        None => world.ability_definition(id)?,
    };
    Some(Facts {
        execution: definition.net_execution_policy,
        security: definition.net_security_policy,
        replicates_input: definition.replicate_input_directly,
        input,
    })
}

/// The one grant a client may start, if it may.
fn startable(world: &World, entity: EntityId, id: DefinitionId) -> Option<AbilityHandle> {
    let mut granted = world
        .abilities(entity)
        .filter_map(|handle| world.ability(handle))
        .filter(|held| held.definition.id == Some(id) && !held.pending_remove);
    let only = granted.next()?;
    let allowed = granted.next().is_none()
        && honours_request(true, only.definition.net_execution_policy)
        && accepts_remote_start(only.definition.net_security_policy);
    allowed.then_some(only.handle)
}

impl Session {
    /// Offer an ability to the client that owns the entity.
    pub fn grant(&mut self, id: NetEntityId, definition: DefinitionId) -> Result<(), NetRefusal> {
        self.author(MessageKind::Grant, id, definition)
    }

    pub fn revoke(&mut self, id: NetEntityId, definition: DefinitionId) -> Result<(), NetRefusal> {
        self.author(MessageKind::Revoke, id, definition)
    }

    fn author(
        &mut self,
        kind: MessageKind,
        id: NetEntityId,
        definition: DefinitionId,
    ) -> Result<(), NetRefusal> {
        if !self.is_authority() {
            return Err(NetRefusal::Policy);
        }
        if !self.catalog.knows(definition) {
            return Err(NetRefusal::UnknownDefinition);
        }
        self.registry.entity(id).ok_or(NetRefusal::UnknownEntity)?;
        let mut message = Message::new(kind, id);
        message.definition = Some(definition);
        self.publish(message, None)
    }

    /// What activating does on this end. A client asks the authority here;
    /// running it, when told to, is the game's part.
    pub fn start(&mut self, world: &World, id: NetEntityId, definition: DefinitionId) -> Start {
        let Some(facts) = self
            .registry
            .entity(id)
            .and_then(|entity| facts(world, entity, definition))
        else {
            return Start::Refused;
        };
        let decided = start_for(self.is_authority(), facts.execution);
        if matches!(decided, Start::RunNow | Start::Refused) {
            return decided;
        }
        if !self.catalog.knows(definition) {
            return Start::Refused;
        }
        if facts.replicates_input {
            let sent = facts
                .input
                .is_some_and(|input| self.send_input(id, definition, input, true).is_ok());
            return if sent { decided } else { Start::Refused };
        }
        if self.strict && !(self.intents.has_capacity() && self.journal.has_room()) {
            return Start::Refused;
        }
        let Some(key) = self.journal.next_key(self.peer) else {
            return Start::Refused;
        };
        if decided == Start::PredictAndAsk && !self.journal.open(key, id) {
            return Start::Refused;
        }
        let mut asking = Message::new(MessageKind::ActivationRequest, id);
        asking.definition = Some(definition);
        asking.prediction = Some(key);
        let sent = self.publish(asking, Some(AUTHORITY_PEER));
        if self.strict && sent.is_err() {
            self.journal.close(key);
            return Start::Refused;
        }
        decided
    }

    /// Say which activation a run is, when the game started it itself.
    pub fn bind_run(
        &mut self,
        id: NetEntityId,
        run: NonZeroI64,
        handle: AbilityHandle,
        activation: ActivationId,
    ) {
        self.bound.insert((id, run.get()), (handle, activation));
    }

    fn issue_run(&mut self, id: NetEntityId) -> Option<NonZeroI64> {
        let held = self.runs.entry(id).or_insert(0);
        *held += 1;
        NonZeroI64::new(*held)
    }

    fn why_not(
        &self,
        world: &World,
        id: NetEntityId,
        definition: DefinitionId,
        key: PredictionKey,
        from: PeerId,
    ) -> Option<NetRefusal> {
        if key.peer != from {
            return Some(NetRefusal::PeerMismatch);
        }
        if !self.registry.is_owned_by(id, from) {
            return Some(NetRefusal::NotOwned);
        }
        let Some(entity) = self.registry.entity(id) else {
            return Some(NetRefusal::Policy);
        };
        if self.strict {
            return None;
        }
        let allowed = facts(world, entity, definition).is_some_and(|facts| {
            honours_request(true, facts.execution) && accepts_remote_start(facts.security)
        });
        (!allowed).then_some(NetRefusal::Policy)
    }

    pub(super) fn honour_request(
        &mut self,
        world: &mut World,
        message: &Message,
        from: PeerId,
        apply: bool,
    ) -> Result<(), NetRefusal> {
        let (Some(definition), Some(key)) = (message.definition, message.prediction) else {
            return Err(NetRefusal::Incomplete);
        };
        let id = message.entity;
        if !self.strict && !self.catalog.knows(definition) {
            return Err(NetRefusal::UnknownDefinition);
        }
        let refusal = self.why_not(world, id, definition, key, from);
        if self.strict && refusal != Some(NetRefusal::PeerMismatch) {
            return self.honour_strictly(world, (id, definition, key), from, apply, refusal);
        }
        if let Some(reason) = refusal {
            if apply && let Some(run) = self.issue_run(id) {
                let kind = MessageKind::ActivationReject;
                self.answer(kind, (id, definition, key), run, from);
            }
            return Err(reason);
        }
        if !apply {
            return Ok(());
        }
        let run = self.issue_run(id).ok_or(NetRefusal::Policy)?;
        let kind = MessageKind::ActivationConfirm;
        self.answer(kind, (id, definition, key), run, from);
        self.note(NetNotice::ActivationRequested {
            entity: id,
            definition,
            key,
            run,
        });
        Ok(())
    }

    fn answer(
        &mut self,
        kind: MessageKind,
        asked: (NetEntityId, DefinitionId, PredictionKey),
        run: NonZeroI64,
        to: PeerId,
    ) {
        let (id, definition, key) = asked;
        let mut made = Message::new(kind, id);
        made.definition = Some(definition);
        made.prediction = Some(key);
        made.run = Some(run);
        // A refusal to publish is noted there; the client asks again.
        let _sent = self.publish(made, Some(to));
    }

    /// Run the request here, once, and keep what came of it.
    fn honour_strictly(
        &mut self,
        world: &mut World,
        asked: (NetEntityId, DefinitionId, PredictionKey),
        sender: PeerId,
        apply: bool,
        refusal: Option<NetRefusal>,
    ) -> Result<(), NetRefusal> {
        let (id, definition, key) = asked;
        let value = key.value.get();
        let full = self.requests.len() >= MAX_REQUEST_PEERS;
        let held = self.requests.get(&sender);
        let highest = held.map_or(0, |held| held.highest);
        if value <= (highest - REQUEST_WINDOW).max(0) || (held.is_none() && full) {
            return Err(NetRefusal::Policy);
        }
        let refused = match refusal {
            Some(reason) => reason,
            None => NetRefusal::Policy,
        };
        if let Some(known) = held.and_then(|held| held.outcomes.get(&value)) {
            if known.entity != id || known.definition != definition {
                return Err(NetRefusal::AlreadyApplied);
            }
            let accepted = known.accepted && refusal.is_none();
            if apply {
                self.publish_outcome(sender, key, accepted);
            }
            return if accepted { Ok(()) } else { Err(refused) };
        }
        let entity = self.registry.entity(id);
        let handle = entity
            .filter(|_| refusal.is_none())
            .and_then(|entity| startable(world, entity, definition));
        if !apply {
            return handle.map(|_| ()).ok_or(refused);
        }
        let run = self.issue_run(id).ok_or(NetRefusal::Policy)?;
        let activation = handle.and_then(|handle| {
            let context = ActivationContext::default();
            let started = world.try_activate(handle, context).ok()?;
            self.bound.insert((id, run.get()), (handle, started));
            Some(started)
        });
        let accepted = activation.is_some();
        let requests = self.requests.entry(sender).or_default();
        requests.outcomes.insert(
            value,
            Outcome {
                entity: id,
                definition,
                run,
                accepted,
                activation,
                succeeded: None,
            },
        );
        requests.highest = requests.highest.max(value);
        let oldest = requests.highest - REQUEST_WINDOW;
        requests.outcomes.retain(|key, _| *key > oldest);
        self.publish_outcome(sender, key, accepted);
        self.report_ends();
        if accepted { Ok(()) } else { Err(refused) }
    }

    /// Say what came of a request, and how it ended if it has.
    fn publish_outcome(&mut self, sender: PeerId, key: PredictionKey, accepted: bool) {
        let held = self.requests.get(&sender);
        let Some(outcome) = held.and_then(|held| held.outcomes.get(&key.value.get()).copied())
        else {
            return;
        };
        let asked = (outcome.entity, outcome.definition, key);
        let kind = if accepted {
            MessageKind::ActivationConfirm
        } else {
            MessageKind::ActivationReject
        };
        self.answer(kind, asked, outcome.run, sender);
        if let (true, Some(succeeded)) = (accepted, outcome.succeeded) {
            self.answer(ending(succeeded), asked, outcome.run, sender);
        }
    }

    /// Tell the clients whose runs ended.
    pub(super) fn report_ends(&mut self) {
        let ended = std::mem::take(&mut *self.ends.0.borrow_mut());
        for (activation, cancelled) in ended {
            self.bound.retain(|_, held| held.1 != activation);
            let found = self.requests.iter_mut().find_map(|(sender, held)| {
                let (value, outcome) = held.outcomes.iter_mut().find(|(_, outcome)| {
                    outcome.activation == Some(activation) && outcome.succeeded.is_none()
                })?;
                outcome.succeeded = Some(!cancelled);
                Some((*sender, *value, *outcome))
            });
            let Some((sender, value, outcome)) = found else {
                continue;
            };
            let Some(value) = NonZeroI64::new(value) else {
                continue;
            };
            let key = PredictionKey {
                peer: sender,
                value,
            };
            let asked = (outcome.entity, outcome.definition, key);
            self.answer(ending(!cancelled), asked, outcome.run, sender);
        }
    }
}

fn ending(succeeded: bool) -> MessageKind {
    if succeeded {
        MessageKind::ActivationFinished
    } else {
        MessageKind::ActivationCancelled
    }
}
