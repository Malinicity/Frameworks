//! Abilities: what one is, giving it, running it and ending it.

mod activate;
mod answers;
mod behaviour;
mod check;
mod commit;
mod cooldown;
mod cost;
mod definition;
mod effects;
mod end;
mod grant;
mod group;
mod input;
mod reading;
mod registry;
mod resume;
mod set;
mod sync;
mod tags;
mod task;
mod tasks;
mod timing;
mod trigger;
mod watch;

pub(crate) use answers::{Answers, CooldownRoom};
pub use behaviour::{Ability, AbilityCx, ActivationContext, CancelReason, Flow, RemovalPolicy};
pub use check::CostCheck;
pub(crate) use commit::Prepared;
pub use commit::{CommitResult, CommitStatus};
pub use cooldown::{CooldownCut, CooldownState};
pub use cost::{
    CommitOutcome, Cost, CostEntry, CostMode, CostStatus, CustomCheck, CustomCost, PreparedCost,
    ResolvedCost,
};
pub use definition::{
    AbilityDefinition, AbilityFactory, ActivationPolicy, EventTrigger, InstancingPolicy,
    NetExecutionPolicy, NetSecurityPolicy, TriggerSource,
};
pub(crate) use effects::PreparedGrant;
pub(crate) use grant::{Abilities, Instance, Run};
pub use grant::{
    AbilityReading, ActivationError, ActivationResult, GrantError, GrantOptions, GrantSource,
    TagRelationship,
};
pub use resume::WaitProgress;
pub use set::{AbilitySet, AbilitySetEntry, AbilitySetHandles};
pub use task::{
    Comparison, Condition, Direction, Edge, GroupMode, InputKey, Outcome, Payload, Removal,
    SyncNeeds, SyncSide, Task, TaskCx, TaskError, TaskStep, Wait, Wake, Which,
};
pub(crate) use tasks::{Member, Waiting};
