//! The bodies one released action already struck, and what an applied impact
//! really did (plan 5.3). Damage and death are effects of the game rules.

use crate::modules::domain_ids::ActorRef;

/// Lives and dies with one released action or projectile.
#[derive(Clone, Debug, Default)]
pub struct HitLedger {
    struck: Vec<(u16, ActorRef)>,
}

impl HitLedger {
    /// True the first time `target` is claimed by the impact `strike`: apply it
    /// now. It stays consumed even if the effect is refused.
    pub fn claim(&mut self, strike: u16, target: ActorRef) -> bool {
        let fresh = !self.struck.contains(&(strike, target));
        if fresh {
            self.struck.push((strike, target));
        }
        fresh
    }
}

/// What an impact really did, from health read before and after it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Receipt {
    pub actual_loss: f64,
    /// This impact took health from above zero to zero.
    pub killed: bool,
}

impl Receipt {
    pub fn from_health(before: f64, after: f64) -> Self {
        Self {
            actual_loss: (before - after).max(0.0),
            killed: before > 0.0 && after <= 0.0,
        }
    }

    /// A zero delta shows no damage number and causes nothing.
    pub fn had_effect(&self) -> bool {
        self.actual_loss > 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::domain_ids::ActorId;

    fn actor(id: u64) -> ActorRef {
        ActorRef {
            id: ActorId(id),
            generation: 1,
        }
    }

    #[test]
    fn a_body_is_claimed_once_for_each_strike() {
        let mut ledger = HitLedger::default();
        assert!(ledger.claim(0, actor(1)));
        assert!(!ledger.claim(0, actor(1)));
        assert!(ledger.claim(1, actor(1)));
        assert!(ledger.claim(0, actor(2)));
    }

    #[test]
    fn g06_a_second_lethal_hit_does_nothing() {
        let first = Receipt::from_health(30.0, 0.0);
        let second = Receipt::from_health(0.0, 0.0);
        assert!(first.killed && first.had_effect());
        assert!(!second.killed && !second.had_effect());
        assert_eq!(first.actual_loss, 30.0);
    }
}
