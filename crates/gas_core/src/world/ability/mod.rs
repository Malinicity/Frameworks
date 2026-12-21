//! Abilities: what one is, giving it, running it and ending it.

mod activate;
mod behaviour;
mod commit;
mod cooldown;
mod cost;
mod definition;
mod effects;
mod end;
mod grant;
mod group;
mod input;
mod registry;
mod set;
mod sync;
mod tags;
mod task;
mod tasks;
mod timing;
mod trigger;
mod watch;

pub use behaviour::{Ability, AbilityCx, ActivationContext, CancelReason, Flow, RemovalPolicy};
pub use commit::{CommitResult, CommitStatus, CostCheck};
pub use cooldown::CooldownState;
pub use cost::{
    CommitOutcome, Cost, CostEntry, CostMode, CostStatus, CustomCheck, CustomCost, PreparedCost,
    ResolvedCost,
};
pub use definition::{
    AbilityDefinition, AbilityFactory, ActivationPolicy, EventTrigger, InstancingPolicy,
    NetExecutionPolicy, NetSecurityPolicy, TriggerSource,
};
pub(crate) use effects::PreparedGrant;
pub(crate) use grant::Abilities;
pub use grant::{
    AbilityReading, ActivationError, GrantError, GrantOptions, GrantSource, TagRelationship,
};
pub use set::{AbilitySet, AbilitySetEntry, AbilitySetHandles};
pub use task::{
    Comparison, Condition, Direction, Edge, GroupMode, InputKey, Outcome, Payload, Removal,
    SyncNeeds, SyncSide, Task, TaskCx, TaskError, TaskStep, Wait, Wake, Which,
};
