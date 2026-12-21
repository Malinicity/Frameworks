//! What one peer says to another, and when it is complete enough to say.

use super::{CueWire, EventWire, NetAim, NetState, Value};
use crate::identity::{DefinitionId, PredictionKey};
use std::num::NonZeroI64;

/// The most hits one aim carries.
pub(super) const MOST_HITS: usize = 31;

/// Names an entity on both ends of a connection. Zero names none.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NetEntityId(NonZeroI64);

impl NetEntityId {
    pub fn new(value: i64) -> Option<Self> {
        NonZeroI64::new(value).map(Self)
    }

    pub fn value(self) -> i64 {
        self.0.get()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MessageKind {
    Grant,
    Revoke,
    ActivationRequest,
    ActivationConfirm,
    ActivationReject,
    StateSnapshot,
    StateDelta,
    Cue,
    TargetData,
    GenericConfirm,
    GenericCancel,
    GameplayEvent,
    InputPressed,
    InputReleased,
    Batch,
    StateAck,
    StateResync,
    ActivationFinished,
    ActivationCancelled,
}

impl MessageKind {
    /// Every kind, in the order of its number on the wire.
    pub(super) const ALL: [Self; 19] = [
        Self::Grant,
        Self::Revoke,
        Self::ActivationRequest,
        Self::ActivationConfirm,
        Self::ActivationReject,
        Self::StateSnapshot,
        Self::StateDelta,
        Self::Cue,
        Self::TargetData,
        Self::GenericConfirm,
        Self::GenericCancel,
        Self::GameplayEvent,
        Self::InputPressed,
        Self::InputReleased,
        Self::Batch,
        Self::StateAck,
        Self::StateResync,
        Self::ActivationFinished,
        Self::ActivationCancelled,
    ];

    pub fn is_state(self) -> bool {
        matches!(self, Self::StateSnapshot | Self::StateDelta)
    }

    pub(super) fn is_input(self) -> bool {
        matches!(self, Self::InputPressed | Self::InputReleased)
    }
}

/// Several messages in one packet, none of them a batch.
#[derive(Clone, Debug, PartialEq)]
pub struct Batch {
    /// Whether one refusal refuses them all.
    pub atomic: bool,
    pub messages: Vec<Message>,
}

impl Batch {
    pub const MOST_MESSAGES: usize = 64;
}

/// What a kind carries beyond the common fields.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Body {
    #[default]
    None,
    State(Box<NetState>),
    Aim(NetAim),
    Event(EventWire),
    Input(i64),
    Batch(Batch),
    Cue(CueWire),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    pub kind: MessageKind,
    pub entity: NetEntityId,
    pub definition: Option<DefinitionId>,
    /// The activation of `entity` the message is about.
    pub run: Option<NonZeroI64>,
    pub prediction: Option<PredictionKey>,
    pub sequence: i64,
    pub baseline: i64,
    pub ticket: i64,
    pub body: Body,
    pub payload: Vec<(Value, Value)>,
}

impl Message {
    pub fn new(kind: MessageKind, entity: NetEntityId) -> Self {
        Self {
            kind,
            entity,
            definition: None,
            run: None,
            prediction: None,
            sequence: 0,
            baseline: 0,
            ticket: 0,
            body: Body::None,
            payload: Vec::new(),
        }
    }

    pub fn is_complete(&self) -> bool {
        use MessageKind as Kind;
        let ticketed = matches!(self.kind, Kind::StateResync | Kind::StateSnapshot);
        if self.ticket < 0 || (self.ticket != 0 && !ticketed) {
            return false;
        }
        let defined = self.definition.is_some();
        let run = self.run.is_some();
        let guessed = self.prediction.is_some();
        match self.kind {
            Kind::Grant | Kind::Revoke | Kind::InputPressed | Kind::InputReleased => defined,
            Kind::ActivationRequest => defined && guessed,
            Kind::ActivationConfirm | Kind::ActivationReject => run && guessed,
            Kind::ActivationFinished | Kind::ActivationCancelled => {
                defined
                    && run
                    && self
                        .prediction
                        .is_some_and(|key| key.peer > 0 && key.value.get() > 0)
            }
            Kind::StateSnapshot | Kind::StateDelta => matches!(self.body, Body::State(_)),
            Kind::TargetData => {
                run && guessed
                    && matches!(&self.body, Body::Aim(aim) if aim.hits.len() <= MOST_HITS)
            }
            Kind::GameplayEvent => matches!(self.body, Body::Event(_)),
            Kind::Batch => matches!(self.body, Body::Batch(_)),
            Kind::StateResync => self.ticket > 0 && !matches!(self.body, Body::State(_)),
            Kind::StateAck => self.sequence > 0,
            Kind::Cue | Kind::GenericConfirm | Kind::GenericCancel => true,
        }
    }
}
