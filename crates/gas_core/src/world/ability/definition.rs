//! What an ability is, as it was authored. A grant keeps its own reference, so
//! nothing changes under it.

use super::{Ability, Cost, CustomCost};
use crate::effects::EffectDefinition;
use crate::identity::DefinitionId;
use crate::tags::{TagId, TagQuery};
use std::rc::Rc;

/// Builds one instance; `None` when it cannot.
pub type AbilityFactory = Rc<dyn Fn() -> Option<Box<dyn Ability>>>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ActivationPolicy {
    #[default]
    Manual,
    OnGranted,
    OnGameplayEvent,
    Passive,
    WhileInputActive,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InstancingPolicy {
    #[default]
    PerActor,
    PerExecution,
    NonInstanced,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NetExecutionPolicy {
    #[default]
    LocalOnly,
    LocalPredicted,
    ServerInitiated,
    ServerOnly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NetSecurityPolicy {
    #[default]
    ClientOrServer,
    ServerOnlyExecution,
    ServerOnlyTermination,
    ServerOnly,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TriggerSource {
    #[default]
    GameplayEvent,
    OwnedTagAdded,
    OwnedTagPresent,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EventTrigger {
    pub source: TriggerSource,
    pub query: TagQuery,
}

#[derive(Clone)]
pub struct AbilityDefinition {
    /// Only a definition that effects or the network name has one.
    pub id: Option<DefinitionId>,
    pub name: String,
    pub factory: AbilityFactory,
    pub activation_policy: ActivationPolicy,
    pub instancing_policy: InstancingPolicy,
    pub net_execution_policy: NetExecutionPolicy,
    pub net_security_policy: NetSecurityPolicy,
    pub replicated: bool,
    pub server_respects_remote_cancellation: bool,
    pub replicate_input_directly: bool,
    pub auto_end_on_activate_return: bool,
    pub retrigger_while_active: bool,
    pub ability_tags: Vec<TagId>,
    pub activation_required: TagQuery,
    pub activation_blocked: TagQuery,
    /// Held by the owner while any activation runs.
    pub activation_owned_tags: Vec<TagId>,
    pub cancel_abilities: TagQuery,
    pub allow_self_cancel: bool,
    pub block_abilities: TagQuery,
    pub source_required: TagQuery,
    pub source_blocked: TagQuery,
    pub target_required: TagQuery,
    pub target_blocked: TagQuery,
    pub triggers: Vec<EventTrigger>,
    pub input_action: Option<Rc<str>>,
    /// Priced at each commit and at the activation gate.
    pub costs: Vec<Cost>,
    /// A charge of the author's own, applied after the priced one.
    pub cost_effect: Option<Rc<EffectDefinition>>,
    pub custom_costs: Vec<Rc<dyn CustomCost>>,
    pub cooldown_effect: Option<Rc<EffectDefinition>>,
    pub shared_cooldown_effects: Vec<Rc<EffectDefinition>>,
    /// Tags of cooldowns other abilities start.
    pub shared_cooldown_tags: Vec<TagId>,
    /// An activation needs the target of its event: without one nothing is paid.
    pub requires_event_target: bool,
}

impl AbilityDefinition {
    pub fn new(factory: AbilityFactory) -> Self {
        Self {
            id: None,
            name: String::new(),
            factory,
            activation_policy: ActivationPolicy::default(),
            instancing_policy: InstancingPolicy::default(),
            net_execution_policy: NetExecutionPolicy::default(),
            net_security_policy: NetSecurityPolicy::default(),
            replicated: false,
            server_respects_remote_cancellation: false,
            replicate_input_directly: false,
            auto_end_on_activate_return: true,
            retrigger_while_active: false,
            ability_tags: Vec::new(),
            activation_required: TagQuery::default(),
            activation_blocked: TagQuery::default(),
            activation_owned_tags: Vec::new(),
            cancel_abilities: TagQuery::default(),
            allow_self_cancel: false,
            block_abilities: TagQuery::default(),
            source_required: TagQuery::default(),
            source_blocked: TagQuery::default(),
            target_required: TagQuery::default(),
            target_blocked: TagQuery::default(),
            triggers: Vec::new(),
            input_action: None,
            costs: Vec::new(),
            cost_effect: None,
            custom_costs: Vec::new(),
            cooldown_effect: None,
            shared_cooldown_effects: Vec::new(),
            shared_cooldown_tags: Vec::new(),
            requires_event_target: false,
        }
    }

    /// A passive ability has one running instance or none.
    pub(crate) fn is_legal(&self) -> bool {
        self.activation_policy != ActivationPolicy::Passive
            || self.instancing_policy != InstancingPolicy::PerExecution
    }

    pub(crate) fn is_per_actor(&self) -> bool {
        self.instancing_policy == InstancingPolicy::PerActor
    }
}
