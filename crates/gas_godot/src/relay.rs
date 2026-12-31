//! What the world tells of an entity, said again as the signals of its node. A
//! signal nobody is connected to costs its question and no more.

use crate::facade::{attribute_name, tag_name};
use crate::host::{component_of, lend};
use crate::kept::release;
use crate::report::report;
use crate::{AbilitySystemComponent, GasNotice, failure_tag, node_of};
use gas_core::identity::{AttributeId, EntityId};
use gas_core::tags::{TagId, TagNotice};
use gas_core::world::{ActorInfo, CuePhase, Listener, Notice, World};
use godot::prelude::*;

macro_rules! signals {
    ($($signal:ident = $name:literal,)*) => {
        /// The signals of the node.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Signal {
            $($signal,)*
        }

        impl Signal {
            pub const ALL: &'static [Self] = &[$(Self::$signal,)*];

            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$signal => $name,)*
                }
            }
        }
    };
}

signals! {
    TagAdded = "tag_added",
    TagCountChanged = "tag_count_changed",
    TagRemoved = "tag_removed",
    FamilyCountChanged = "tag_or_child_count_changed",
    FamilyPresenceChanged = "tag_or_child_presence_changed",
    AttributeChanged = "attribute_changed",
    AppliedToTarget = "effect_applied_to_target",
    Received = "effect_received",
    Refused = "effect_application_refused",
    ApplicationFinished = "gameplay_effect_application_finished",
    Executed = "gameplay_effect_executed",
    EventReceived = "gameplay_event_received",
    EffectAdded = "active_effect_added",
    EffectRemoved = "active_effect_removed",
    EffectRefreshed = "active_effect_refreshed",
    ActivationFailed = "ability_activation_failed",
    ActivationFailedWithTag = "ability_activation_failed_with_tag",
    Granted = "ability_granted",
    Committed = "ability_committed",
    CueExecuted = "cue_executed",
    Confirmed = "generic_confirmed",
    Cancelled = "generic_cancelled",
    Activated = "ability_activated",
    ActorChanged = "ability_actor_info_changed",
    Ended = "ability_runtime_ended",
    MagnitudeCycle = "live_magnitude_cycle_aborted",
    InhibitionChanged = "active_effect_inhibition_changed",
    RequirementCycle = "effect_requirement_cycle_aborted",
    TimeChanged = "active_effect_time_changed",
    SpecChanged = "ability_spec_changed",
    StackChanged = "active_effect_stack_changed",
    StackOverflowed = "active_effect_stack_overflowed",
    RemovalFinished = "gameplay_effect_removal_finished",
}

pub(crate) struct Relay {
    /// One name per signal, in their order.
    names: Vec<StringName>,
    component: InstanceId,
}

fn tag_said(world: &World, tag: TagId) -> Variant {
    tag_name(world, tag).0.to_variant()
}

fn attribute_said(id: Option<AttributeId>) -> Variant {
    id.map_or_else(StringName::default, attribute_name)
        .to_variant()
}

fn entity_node(entity: Option<EntityId>) -> Variant {
    entity.and_then(component_of).to_variant()
}

fn body(info: &ActorInfo) -> Variant {
    info.avatar.and_then(node_of).to_variant()
}

/// The signals a notice is said as, in the order the original emits them.
fn said_as(notice: &Notice) -> [Option<Signal>; 2] {
    let one = |signal| [Some(signal), None];
    match notice {
        Notice::Tag(TagNotice::Added(_)) => one(Signal::TagAdded),
        Notice::Tag(TagNotice::Removed(_)) => one(Signal::TagRemoved),
        Notice::Tag(TagNotice::CountChanged(..)) => one(Signal::TagCountChanged),
        Notice::Tag(TagNotice::FamilyCountChanged(..)) => one(Signal::FamilyCountChanged),
        Notice::Tag(TagNotice::FamilyPresenceChanged(..)) => one(Signal::FamilyPresenceChanged),
        Notice::AttributeChanged { .. } => one(Signal::AttributeChanged),
        Notice::AppliedToTarget { .. } => one(Signal::AppliedToTarget),
        Notice::Received { .. } => one(Signal::Received),
        Notice::Refused(_) => one(Signal::Refused),
        Notice::ApplicationFinished(_) => one(Signal::ApplicationFinished),
        Notice::EffectExecuted { .. } => one(Signal::Executed),
        Notice::GameplayEvent(_) => one(Signal::EventReceived),
        Notice::EffectAdded(_) => one(Signal::EffectAdded),
        Notice::EffectRemoved { .. } => {
            [Some(Signal::EffectRemoved), Some(Signal::RemovalFinished)]
        }
        Notice::EffectRefreshed(_) => one(Signal::EffectRefreshed),
        Notice::ActivationFailed { .. } => [
            Some(Signal::ActivationFailed),
            Some(Signal::ActivationFailedWithTag),
        ],
        Notice::AbilityGranted(_) => one(Signal::Granted),
        Notice::AbilityCommitted { .. } => one(Signal::Committed),
        Notice::Cue {
            phase: CuePhase::Execute,
            ..
        }
        | Notice::DirectCue {
            phase: CuePhase::Execute,
            ..
        } => one(Signal::CueExecuted),
        Notice::InputDecided { confirmed: true } => one(Signal::Confirmed),
        Notice::InputDecided { confirmed: false } => one(Signal::Cancelled),
        Notice::AbilityActivated { .. } => one(Signal::Activated),
        Notice::ActorInfoChanged { .. } => one(Signal::ActorChanged),
        Notice::AbilityEnded { .. } => one(Signal::Ended),
        Notice::MagnitudeCycle(_) => one(Signal::MagnitudeCycle),
        Notice::InhibitionChanged { .. } => one(Signal::InhibitionChanged),
        Notice::RequirementCycle(_) => one(Signal::RequirementCycle),
        Notice::TimeChanged { .. } => one(Signal::TimeChanged),
        Notice::AbilitySpecChanged(_) => one(Signal::SpecChanged),
        Notice::StackChanged { .. } => one(Signal::StackChanged),
        Notice::StackOverflowed(_) => one(Signal::StackOverflowed),
        Notice::Cue { .. }
        | Notice::DirectCue { .. }
        | Notice::TagRefused(_)
        | Notice::TickBacklog { .. }
        | Notice::CommandSettled(_)
        | Notice::TriggerCycle => [None, None],
    }
}

/// The arguments of one signal, on the stack: emitting asks this library for nothing more
/// than the engine binding does.
enum Arguments {
    Zero,
    One([Variant; 1]),
    Two([Variant; 2]),
    Three([Variant; 3]),
    Four([Variant; 4]),
}

impl Arguments {
    fn said(&self) -> &[Variant] {
        match self {
            Self::Zero => &[],
            Self::One(said) => said,
            Self::Two(said) => said,
            Self::Three(said) => said,
            Self::Four(said) => said,
        }
    }
}

/// `carried` is left holding the notice the signal carries, when it carries one.
fn arguments(
    world: &World,
    entity: EntityId,
    signal: Signal,
    notice: &Notice,
    carried: &mut Option<Gd<GasNotice>>,
) -> Arguments {
    let mut carry = || {
        let mut value = GasNotice::told(entity, notice);
        value.bind_mut().name_subjects(world);
        let said = value.to_variant();
        *carried = Some(value);
        said
    };
    let one = |said| Arguments::One([said]);
    let two = |first, second| Arguments::Two([first, second]);
    match notice {
        Notice::Tag(TagNotice::Added(tag) | TagNotice::Removed(tag)) => one(tag_said(world, *tag)),
        Notice::Tag(
            TagNotice::CountChanged(tag, count) | TagNotice::FamilyCountChanged(tag, count),
        ) => two(tag_said(world, *tag), i64::from(*count).to_variant()),
        Notice::Tag(TagNotice::FamilyPresenceChanged(tag, present)) => {
            two(tag_said(world, *tag), present.to_variant())
        }
        Notice::AttributeChanged {
            attribute,
            old,
            new,
            ..
        } => Arguments::Four([
            attribute_said(Some(*attribute)),
            old.to_variant(),
            new.to_variant(),
            carry(),
        ]),
        Notice::AppliedToTarget { target, .. } => two(entity_node(Some(*target)), carry()),
        Notice::Received { source, .. } => two(entity_node(*source), carry()),
        Notice::Refused(refusal) => two(
            (refusal.status as i64).to_variant(),
            attribute_said(refusal.attribute),
        ),
        Notice::ActivationFailed { error, .. } if signal == Signal::ActivationFailedWithTag => {
            two(carry(), failure_tag(*error).to_variant())
        }
        Notice::Cue { tag, .. } => one(tag_said(world, *tag)),
        Notice::DirectCue { params, .. } => one(tag_said(world, params.tag)),
        Notice::InputDecided { .. } => Arguments::Zero,
        Notice::ActorInfoChanged { old, new } => two(body(old), body(new)),
        Notice::MagnitudeCycle(attribute) => one(attribute_said(Some(*attribute))),
        Notice::InhibitionChanged { inhibited, .. } => two(carry(), inhibited.to_variant()),
        Notice::TimeChanged { remaining, .. } => two(carry(), remaining.to_variant()),
        Notice::StackChanged { before, after, .. } => Arguments::Three([
            carry(),
            i64::from(*before).to_variant(),
            i64::from(*after).to_variant(),
        ]),
        _ => one(carry()),
    }
}

impl Relay {
    pub(crate) fn new(component: InstanceId) -> Self {
        let names = Signal::ALL.iter();
        Self {
            names: names
                .map(|signal| StringName::from(signal.name()))
                .collect(),
            component,
        }
    }
}

impl Listener for Relay {
    fn notify(&self, world: &mut World, entity: EntityId, notice: &Notice) {
        crate::cues::present(world, entity, notice);
        #[cfg(debug_assertions)]
        crate::inspect::heard(world, entity, notice);
        let said = said_as(notice);
        if said[0].is_none() {
            return;
        }
        let Ok(mut node) = Gd::<AbilitySystemComponent>::try_from_instance_id(self.component)
        else {
            return;
        };
        for signal in said.into_iter().flatten() {
            let Some(name) = self.names.get(signal as usize) else {
                continue;
            };
            if !node.has_connections(name) {
                continue;
            }
            let mut carried = None;
            let arguments = arguments(world, entity, signal, notice, &mut carried);
            let lent = lend(world, || {
                if node.try_emit_signal(name, arguments.said()).is_err() {
                    report(&["GAS_Core: a signal could not be emitted."]);
                }
            });
            // The arguments go first: what nobody kept is free to be written again.
            drop(arguments);
            if let Some(carried) = carried {
                release(carried);
            }
            if let Err(error) = lent {
                report(&["GAS_Core: ", error.reason()]);
                return;
            }
        }
    }
}
