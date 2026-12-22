//! What a session tells the game, and why it turns a message down.

use super::{CueWire, DecodeError, MessageKind, NetEntityId, NetState, PredictionKey};
use crate::identity::DefinitionId;
use std::num::NonZeroI64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NetRefusal {
    WrongDirection,
    Incomplete,
    UnknownEntity,
    UnknownDefinition,
    NotOwned,
    Policy,
    AlreadyApplied,
    OutOfOrder,
    NothingToUpdate,
    PeerMismatch,
    TargetUnknown,
    TargetUnreachable,
    TargetInvalid,
    ActivationUnknown,
    SendFailed,
    BatchTooLarge,
    BatchEmpty,
    BatchMemberRefused,
    Decode(DecodeError),
}

#[derive(Clone, Debug, PartialEq)]
pub enum NetNotice {
    Refused {
        entity: Option<NetEntityId>,
        kind: Option<MessageKind>,
        reason: NetRefusal,
    },
    Granted {
        entity: NetEntityId,
        definition: DefinitionId,
    },
    Revoked {
        entity: NetEntityId,
        definition: DefinitionId,
    },
    /// The authority agreed to a client's request: run it, unless the session
    /// is strict and already did.
    ActivationRequested {
        entity: NetEntityId,
        definition: DefinitionId,
        key: PredictionKey,
        run: NonZeroI64,
    },
    ActivationAnswered {
        entity: NetEntityId,
        key: PredictionKey,
        run: Option<NonZeroI64>,
        accepted: bool,
    },
    /// The authority's state says an ability started or stopped.
    ActivationReplicated {
        entity: NetEntityId,
        definition: DefinitionId,
        running: bool,
    },
    ActivationTimedOut {
        key: PredictionKey,
        entity: NetEntityId,
    },
    ActivationTerminal {
        key: PredictionKey,
        run: NonZeroI64,
        succeeded: bool,
    },
    StateApplied {
        entity: NetEntityId,
        state: NetState,
    },
    /// Part of a prediction could not be reversed; the state was asked for.
    ReconciliationRequired {
        entity: NetEntityId,
    },
    Cue {
        entity: NetEntityId,
        cue: CueWire,
    },
}
