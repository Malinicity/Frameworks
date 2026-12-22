//! The network from a graph: what a game in Rust does with `open_net`,
//! `bind_net` and the session, one call each.

use crate::report::{refused, report};
use crate::{AbilitySystemComponent, GasGrant, net};
use gas_core::net::Start;
use godot::prelude::*;

#[godot_api(secondary)]
impl AbilitySystemComponent {
    /// Serves on `port` as the authority. Answers `false` when a network is
    /// already open or the port could not be taken.
    #[func]
    pub fn host_network(&self, port: i64) -> bool {
        let node = self.base().clone().upcast::<Node>();
        net::host(&node, port)
    }

    /// Joins the authority at `address` and `port` as a replica.
    #[func]
    pub fn join_network(&self, address: GString, port: i64) -> bool {
        let node = self.base().clone().upcast::<Node>();
        net::join(&node, &address.to_string(), port)
    }

    #[func]
    pub fn close_network(&self) {
        net::close();
    }

    /// Names this entity `id` on the network, the same on every end. `owner` is
    /// the peer the authority lets ask for it, or zero for none; shared again
    /// under the same id, only the owner changes.
    #[func]
    pub fn share_on_network(&self, id: i64, owner: i64) -> bool {
        let owner = (owner != 0).then_some(owner);
        net::attach(self.entity(), self.base().instance_id(), id, owner)
    }

    /// Asks to activate `grant` from this end. `run`: activate it here.
    /// `predict`: activate it here too, the authority decides. `wait`: only the
    /// authority runs it. Either way `activation_answered` says what it decided.
    /// `refused`: nothing was asked.
    #[func]
    pub fn request_activation(&self, grant: Gd<GasGrant>) -> GString {
        let handle = grant.bind().handle();
        let decided = match self.entity() {
            Some(entity) if handle.entity() == entity => net::start(entity, handle),
            _ => {
                refused(&["GAS_Core: the grant is not one of this component's, or it is gone."]);
                Start::Refused
            }
        };
        if decided == Start::Refused {
            report(&["GAS_Core: the activation was not asked."]);
        }
        GString::from(match decided {
            Start::RunNow => "run",
            Start::PredictAndAsk => "predict",
            Start::AskAndWait => "wait",
            Start::Refused => "refused",
        })
    }
}
