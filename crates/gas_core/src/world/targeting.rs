//! Applying to an aim: each entity once, each with its own hits.

use super::World;
use crate::effects::{EffectDefinition, EffectSpec};
use crate::identity::{AbilityHandle, ActivationId, EntityId};
use crate::signals::TargetData;
use crate::targeting::TargetReport;
use std::rc::Rc;

/// What to do with the next target.
enum Aim {
    Apply,
    Reject,
    Stop,
}

impl World {
    /// Send one spec to every entity of an aim. What the spec captures for
    /// the first target stays with it for the rest.
    pub fn apply_to_targets(
        &mut self,
        source: EntityId,
        spec: &EffectSpec,
        data: &TargetData,
        report: &mut TargetReport,
    ) {
        let mut sent = self.copied_spec(spec);
        let room = Rc::make_mut(&mut sent);
        self.apply_each(source, room, data, report, |_, _| Aim::Apply);
        // The aim is not held by a spec that waits to be written again.
        room.aimed = None;
        self.scratch.specs.keep(&sent);
    }

    /// Apply to an aim on behalf of a granted ability: at its level, to the
    /// targets its tags accept, and for as long as `run` lasts.
    pub fn aim_ability(
        &mut self,
        handle: AbilityHandle,
        run: Option<ActivationId>,
        definition: &Rc<EffectDefinition>,
        data: &TargetData,
        report: &mut TargetReport,
    ) {
        let Some(level) = self.ability(handle).map(|reading| reading.level) else {
            report.clear();
            return;
        };
        let source = handle.entity();
        let mut spec = self.make_spec(Some(source), definition, level);
        spec.context.ability = Some(handle);
        self.apply_each(source, &mut spec, data, report, |world, target| {
            if run.is_some_and(|run| !world.is_activation_current(handle, run)) {
                Aim::Stop
            } else if world.accepts_target(handle, target) {
                Aim::Apply
            } else {
                Aim::Reject
            }
        });
    }

    fn apply_each(
        &mut self,
        source: EntityId,
        spec: &mut EffectSpec,
        data: &TargetData,
        report: &mut TargetReport,
        gate: impl Fn(&Self, EntityId) -> Aim,
    ) {
        report.clear();
        for (collider, entity) in data.colliders() {
            if self.entity(source).is_none() {
                break;
            }
            let living = entity.filter(|&entity| self.entity(entity).is_some());
            let verdict = living.map(|target| gate(self, target));
            if matches!(verdict, Some(Aim::Stop)) {
                break;
            }
            report.attempted += 1;
            let (Some(target), Some(verdict)) = (living, verdict) else {
                report.missing.push(collider);
                continue;
            };
            // Two bodies of one entity are one target.
            if report.reached(target) {
                continue;
            }
            if matches!(verdict, Aim::Reject) {
                report.rejected.push(target);
                continue;
            }
            let mut told = self.scratch.aims.take(TargetData::new);
            Rc::make_mut(&mut told).keep_only(data, collider);
            self.scratch.aims.keep(&told);
            spec.aimed = Some(told);
            let result = self.apply_spec_to_target(source, spec, target);
            report.applications.push((target, result));
            if result.is_ok() {
                report.applied.push(target);
            } else {
                report.rejected.push(target);
            }
        }
    }
}
