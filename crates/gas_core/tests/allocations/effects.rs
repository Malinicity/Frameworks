//! The effects the allocation tests of warmed dispatch are played with.

use super::dispatch::{HEALTH, Names};
use gas_core::attributes::{AttributeRef, ModifierOp};
use gas_core::effects::{
    CaptureActor, CaptureDefinition, CapturePolicy, CaptureValue, Component, CueBinding, CueKind,
    DurationPolicy, EffectDefinition, EffectQuery, Modifier, StackingType,
};
use gas_core::magnitudes::{AttributeBased, Calculation, Magnitude, Scalable, Shape};
use gas_core::tags::{Operator, TagId, TagQuery, TagQueryExpression};
use std::rc::Rc;

pub(super) fn query(tag: TagId) -> TagQuery {
    TagQuery::new(TagQueryExpression {
        operator: Operator::AnyOf,
        tags: vec![tag],
        expressions: Vec::new(),
    })
}

pub(super) fn drains(value: f64) -> Modifier {
    Modifier {
        attribute: AttributeRef {
            set: None,
            attribute: HEALTH,
        },
        operation: ModifierOp::Add,
        magnitude: Magnitude::Scalable(Scalable::flat(value)),
        channel: 0,
        source_requirements: TagQuery::default(),
        target_requirements: TagQuery::default(),
    }
}

/// An instant hit that reads the health of its source.
pub(super) fn hit() -> Rc<EffectDefinition> {
    let mut made = EffectDefinition::new(DurationPolicy::Instant);
    let mut modifier = drains(0.0);
    modifier.magnitude = Magnitude::AttributeBased(Box::new(AttributeBased {
        capture: CaptureDefinition {
            actor: CaptureActor::Source,
            attribute: modifier.attribute,
            value: CaptureValue::Current,
            policy: CapturePolicy::Snapshot,
        },
        calculation: Calculation::Magnitude,
        shape: Shape {
            coefficient: Some(Scalable::flat(-0.0001)),
            pre_add: None,
            post_add: None,
        },
        curve: None,
        source_requirements: TagQuery::default(),
        target_requirements: TagQuery::default(),
    }));
    made.modifiers = vec![modifier];
    Rc::new(made)
}

pub(super) fn timed(names: Names) -> Rc<EffectDefinition> {
    let mut made = EffectDefinition::new(DurationPolicy::Infinite);
    made.components = vec![
        Component::TargetTags(vec![names.cue]),
        Component::AssetTags(vec![names.heard]),
    ];
    made.modifiers = vec![drains(-1.0)];
    Rc::new(made)
}

/// A timed effect that joins the one already on its target.
pub(super) fn stacked() -> Rc<EffectDefinition> {
    let mut made = EffectDefinition::new(DurationPolicy::Infinite);
    made.stacking.kind = StackingType::AggregateByTarget;
    made.modifiers = vec![drains(-0.001)];
    Rc::new(made)
}

/// A timed effect that takes off the ones tagged `heard` as it arrives, and reads the health of
/// whoever it arrives at.
pub(super) fn cleanse(names: Names) -> Rc<EffectDefinition> {
    let mut made = EffectDefinition::new(DurationPolicy::Instant);
    made.components = vec![Component::RemoveOther(EffectQuery {
        asset_tags: query(names.heard),
        ..EffectQuery::default()
    })];
    let mut modifier = drains(0.0);
    modifier.magnitude = Magnitude::AttributeBased(Box::new(AttributeBased {
        capture: CaptureDefinition {
            actor: CaptureActor::Target,
            attribute: modifier.attribute,
            value: CaptureValue::Current,
            policy: CapturePolicy::Snapshot,
        },
        calculation: Calculation::Magnitude,
        shape: Shape {
            coefficient: Some(Scalable::flat(-0.0001)),
            pre_add: None,
            post_add: None,
        },
        curve: None,
        source_requirements: TagQuery::default(),
        target_requirements: TagQuery::default(),
    }));
    made.modifiers = vec![modifier];
    Rc::new(made)
}

/// Drains its target by the health its source has at each moment.
pub(super) fn follows() -> Rc<EffectDefinition> {
    let mut made = EffectDefinition::new(DurationPolicy::Infinite);
    let mut modifier = drains(0.0);
    modifier.magnitude = Magnitude::AttributeBased(Box::new(AttributeBased {
        capture: CaptureDefinition {
            actor: CaptureActor::Source,
            attribute: modifier.attribute,
            value: CaptureValue::Current,
            policy: CapturePolicy::Live,
        },
        calculation: Calculation::Magnitude,
        shape: Shape {
            coefficient: Some(Scalable::flat(-0.0001)),
            pre_add: None,
            post_add: None,
        },
        curve: None,
        source_requirements: TagQuery::default(),
        target_requirements: TagQuery::default(),
    }));
    made.modifiers = vec![modifier];
    Rc::new(made)
}

/// Ticks far more often than a frame can pay, so that it always owes some.
pub(super) fn ticking_often() -> Rc<EffectDefinition> {
    let mut made = EffectDefinition::new(DurationPolicy::Infinite);
    made.period = 0.000_5;
    made.modifiers = vec![drains(0.0)];
    Rc::new(made)
}

/// An instant effect with a cue of its own.
pub(super) fn sounding(names: Names) -> Rc<EffectDefinition> {
    let mut made = EffectDefinition::new(DurationPolicy::Instant);
    made.cues = vec![CueBinding {
        tag: names.cue,
        kind: CueKind::OnApplication,
        magnitude_attribute: None,
        min_level: 0.0,
        max_level: 1.0,
        local_only: false,
    }];
    Rc::new(made)
}
