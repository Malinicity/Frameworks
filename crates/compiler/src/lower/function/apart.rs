//! Paths of execution that part are lowered apart: the fault of one does not
//! keep the others from being checked.

use super::Builder;
use crate::ir::BlockId;
use crate::refusal::{Reason, Refusal};

impl Builder<'_, '_> {
    /// Lower one path. Its fault is kept, a block that stays empty stands for
    /// it, and what comes after the fault is not looked at, so nothing is told
    /// that only follows from it.
    pub(in crate::lower) fn apart(
        &mut self,
        lower: impl FnOnce(&mut Self) -> Result<BlockId, Refusal>,
    ) -> Result<BlockId, Refusal> {
        let guarded = self.guarded;
        lower(self).or_else(|refusal| self.broke(refusal, guarded))
    }

    fn broke(&mut self, refusal: Refusal, guarded: u32) -> Result<BlockId, Refusal> {
        // A bound that was passed, or a fault of the compiler itself, leaves
        // nothing else to be checked.
        if matches!(refusal.reason, Reason::TooLarge(_) | Reason::Internal(_)) {
            return Err(refusal);
        }
        self.faults.push(refusal);
        // A value that broke off left the count of what guards it behind.
        self.guarded = guarded;
        self.reserve()
    }
}
