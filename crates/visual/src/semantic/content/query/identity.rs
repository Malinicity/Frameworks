//! The identity each test of a query keeps for as long as it is in it, given
//! from the query's own counter as the parts of a state tree are: no other test
//! is ever given that one again.

use super::Query;

impl Query {
    /// Give every test that has none the next identity of this query. False
    /// when the counter is spent.
    pub fn number(&mut self) -> bool {
        let mut whole = true;
        for test in self.tests.iter_mut().filter(|test| test.id == 0) {
            match self.issued.checked_add(1) {
                Some(next) => {
                    self.issued = next;
                    test.id = next;
                }
                None => whole = false,
            }
        }
        whole
    }

    /// The identity of every test in the order they are written. Zero for one
    /// that has none.
    pub fn identities(&self) -> impl Iterator<Item = u32> {
        self.tests.iter().map(|test| test.id)
    }

    /// Take the identities as they were written, in that order. False when
    /// there are not as many as there are tests.
    pub fn identify(&mut self, issued: u32, identities: &[u32]) -> bool {
        if identities.len() != self.tests.len() {
            return false;
        }
        self.issued = issued;
        for (test, id) in self.tests.iter_mut().zip(identities) {
            test.id = *id;
        }
        true
    }

    /// Whether the identities say more than the places of the tests do: one is
    /// not the one its place would be given, or one was given and is gone.
    pub fn renumbered(&self) -> bool {
        let mut count = 0u32;
        let moved = self.identities().any(|id| {
            count = count.saturating_add(1);
            id != 0 && id != count
        });
        moved || self.issued > count
    }

    /// No identity is given twice, and none that was never issued.
    pub(super) fn admit_identities(&self) -> bool {
        let mut seen = std::collections::BTreeSet::new();
        let mut held = self.identities().filter(|id| *id != 0);
        held.all(|id| id <= self.issued && seen.insert(id))
    }
}
