//! What a client predicts, and what the authority's answer does to it.

use super::Session;
use crate::identity::{AttributeId, CueHandle, EffectHandle, EntityId};
use crate::net::intents::Intent;
use crate::net::journal::Change;
use crate::net::stream::RETRY_MSEC;
use crate::net::{
    MOST_TAG_MUTATIONS, Message, MessageKind, NetEntityId, NetNotice, NetRefusal, PredictionKey,
};
use crate::tags::TagId;
use crate::world::World;
use std::num::NonZeroI64;

impl Session {
    /// The open prediction writes about `id` go under.
    fn prediction(&self, id: NetEntityId) -> Result<(PredictionKey, EntityId), NetRefusal> {
        let key = self.journal.window(id).ok_or(NetRefusal::Policy)?;
        let entity = self.registry.entity(id).ok_or(NetRefusal::UnknownEntity)?;
        Ok((key, entity))
    }

    /// Set a base value ahead of the authority.
    pub fn predict_base(
        &mut self,
        world: &mut World,
        id: NetEntityId,
        attribute: AttributeId,
        value: f64,
    ) -> Result<(), NetRefusal> {
        let (key, entity) = self.prediction(id)?;
        let written = world
            .predict_base(entity, attribute, value)
            .ok_or(NetRefusal::Policy)?;
        let change = Change::Attribute {
            attribute,
            receipt: written.receipt,
            base: written.base,
            revision: written.revision,
            before_revision: written.before_revision,
        };
        self.journal.record(key, id, change);
        Ok(())
    }

    /// Pay a cost ahead of the authority.
    pub fn predict_cost(
        &mut self,
        world: &mut World,
        id: NetEntityId,
        attribute: AttributeId,
        charged: f64,
    ) -> Result<(), NetRefusal> {
        let (_, entity) = self.prediction(id)?;
        let base = world
            .attributes(entity)
            .and_then(|held| held.base(attribute))
            .filter(|_| charged.is_finite() && charged >= 0.0)
            .ok_or(NetRefusal::Policy)?;
        self.predict_base(world, id, attribute, base - charged)
    }

    pub fn predict_tag(
        &mut self,
        world: &mut World,
        id: NetEntityId,
        tag: TagId,
        wanted: u32,
    ) -> Result<(), NetRefusal> {
        let (key, entity) = self.prediction(id)?;
        let held = world.tags(entity).is_some_and(|held| {
            u64::from(held.count_exact(tag).abs_diff(wanted)) <= MOST_TAG_MUTATIONS
        });
        let written = held
            .then(|| world.predict_tag(entity, tag, wanted))
            .flatten()
            .ok_or(NetRefusal::Policy)?;
        let change = Change::Tag {
            tag,
            old: written.old,
            new: wanted,
            revision: written.revision,
            before_revision: written.before_revision,
        };
        self.journal.record(key, id, change);
        Ok(())
    }

    /// Note a cooldown the client applied, to remove it if refused.
    pub fn predict_cooldown(
        &mut self,
        id: NetEntityId,
        applied: EffectHandle,
    ) -> Result<(), NetRefusal> {
        let (key, _) = self.prediction(id)?;
        self.journal.record(key, id, Change::Effect(applied));
        Ok(())
    }

    /// Note a cue the client started, to stop it if refused.
    pub fn predict_cue(&mut self, id: NetEntityId, cue: CueHandle) -> Result<(), NetRefusal> {
        let (key, _) = self.prediction(id)?;
        self.journal.record(key, id, Change::Cue(cue));
        Ok(())
    }

    pub(super) fn settle(
        &mut self,
        world: &mut World,
        message: &Message,
        apply: bool,
    ) -> Result<(), NetRefusal> {
        let key = message.prediction.ok_or(NetRefusal::Incomplete)?;
        if self.strict {
            return self.settle_leased(world, message, key, apply);
        }
        let accepted = match message.kind {
            MessageKind::ActivationConfirm => true,
            MessageKind::ActivationReject => false,
            _ => return Err(NetRefusal::Policy),
        };
        if !apply {
            return Ok(());
        }
        if accepted {
            self.journal.accept(key);
        } else {
            self.reject(world, key);
        }
        self.answered(world, (message.entity, key), message.run, accepted);
        Ok(())
    }

    /// The open prediction about an entity, for what waits on its answer.
    pub fn prediction_key(&self, id: NetEntityId) -> Option<PredictionKey> {
        self.journal.window(id)
    }

    /// Tell the game, and the sync points waiting on `key`.
    fn answered(
        &mut self,
        world: &mut World,
        (entity, key): (NetEntityId, PredictionKey),
        run: Option<NonZeroI64>,
        accepted: bool,
    ) {
        let attached: Vec<EntityId> = self
            .registry
            .ids()
            .filter_map(|id| self.registry.entity(id))
            .collect();
        for held in attached {
            world.sync_answered(held, key, accepted);
        }
        self.note(NetNotice::ActivationAnswered {
            entity,
            key,
            run,
            accepted,
        });
    }

    /// Answer a request a strict client is keeping.
    fn settle_leased(
        &mut self,
        world: &mut World,
        message: &Message,
        key: PredictionKey,
        apply: bool,
    ) -> Result<(), NetRefusal> {
        let run = message.run.ok_or(NetRefusal::AlreadyApplied)?;
        let intent = self
            .intents
            .answered(message)
            .filter(|held| held.admitted_run.is_none_or(|admitted| admitted == run))
            .cloned()
            .ok_or(NetRefusal::AlreadyApplied)?;
        if !apply {
            return Ok(());
        }
        if message.kind == MessageKind::ActivationReject {
            self.intents.remove(key);
            if intent.admitted_run.is_some() {
                self.expire(world, &intent);
            } else {
                self.reject(world, key);
                self.answered(world, (message.entity, key), Some(run), false);
            }
            return Ok(());
        }
        let terminal = message.kind != MessageKind::ActivationConfirm;
        let first = intent.admitted_run.is_none();
        self.intents.admit_run(key, run, self.clock, RETRY_MSEC);
        if terminal {
            self.intents.remove(key);
        }
        if first {
            let waiting = self.intents.keys();
            self.journal.accept_separate(key, &waiting);
            if intent.prediction_reversed {
                self.request_reconciliation(intent.entity);
            }
            self.answered(world, (message.entity, key), Some(run), true);
        }
        if terminal {
            self.note(NetNotice::ActivationTerminal {
                key,
                run,
                succeeded: message.kind == MessageKind::ActivationFinished,
            });
        }
        Ok(())
    }

    /// Undo what was predicted under `key` and ask for what cannot be undone.
    fn reject(&mut self, world: &mut World, key: PredictionKey) {
        let descendants = self.intents.invalidate_under(key);
        let registry = &self.registry;
        let rejection = self.journal.reject(key, world, |id| registry.entity(id));
        for id in descendants {
            self.request_reconciliation(id);
        }
        for id in rejection.unresolved {
            self.request_reconciliation(id);
            self.note(NetNotice::ReconciliationRequired { entity: id });
        }
    }

    /// Give up on a request the authority did not answer in time.
    pub(super) fn expire(&mut self, world: &mut World, intent: &Intent) {
        let unanswered = intent.admitted_run.is_none();
        if unanswered {
            self.reject(world, intent.key);
        }
        if self.registry.entity(intent.entity).is_some() {
            self.request_reconciliation(intent.entity);
        }
        self.note(NetNotice::ActivationTimedOut {
            key: intent.key,
            entity: intent.entity,
        });
        if unanswered {
            self.answered(world, (intent.entity, intent.key), None, false);
        }
    }
}
