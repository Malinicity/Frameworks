//! Who may say what, and what a request is allowed to start.

use super::{Message, MessageKind};
use crate::world::{NetExecutionPolicy, NetSecurityPolicy};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Authority,
    Client,
}

/// What asking to activate does where it is asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    RunNow,
    /// Run it now and ask the authority to agree.
    PredictAndAsk,
    AskAndWait,
    Refused,
}

/// Whether this end may act on the message at all.
pub fn accepts(role: Role, message: &Message) -> bool {
    use MessageKind as Kind;
    if !message.is_complete() {
        return false;
    }
    match message.kind {
        Kind::GameplayEvent | Kind::Batch => true,
        Kind::ActivationRequest
        | Kind::TargetData
        | Kind::GenericConfirm
        | Kind::GenericCancel
        | Kind::InputPressed
        | Kind::InputReleased
        | Kind::StateAck
        | Kind::StateResync => role == Role::Authority,
        Kind::Grant
        | Kind::Revoke
        | Kind::ActivationConfirm
        | Kind::ActivationReject
        | Kind::ActivationFinished
        | Kind::ActivationCancelled
        | Kind::StateSnapshot
        | Kind::StateDelta
        | Kind::Cue => role == Role::Client,
    }
}

pub fn start_for(authority: bool, policy: NetExecutionPolicy) -> Start {
    match policy {
        _ if authority => Start::RunNow,
        NetExecutionPolicy::LocalOnly => Start::RunNow,
        NetExecutionPolicy::LocalPredicted => Start::PredictAndAsk,
        NetExecutionPolicy::ServerInitiated => Start::AskAndWait,
        NetExecutionPolicy::ServerOnly => Start::Refused,
    }
}

/// Whether the authority listens to a client about this ability.
pub fn honours_request(owns_entity: bool, policy: NetExecutionPolicy) -> bool {
    owns_entity && start_for(false, policy) != Start::Refused
}

pub fn accepts_remote_start(policy: NetSecurityPolicy) -> bool {
    matches!(
        policy,
        NetSecurityPolicy::ClientOrServer | NetSecurityPolicy::ServerOnlyTermination
    )
}

pub fn accepts_remote_end(policy: NetSecurityPolicy, respects_cancellation: bool) -> bool {
    respects_cancellation
        && matches!(
            policy,
            NetSecurityPolicy::ClientOrServer | NetSecurityPolicy::ServerOnlyExecution
        )
}
