//! Bounds on what one compilation may build or walk. Work is paid for before
//! it is done, so a document past a bound is refused instead of exhausting
//! the memory or the stack of the thread that compiles it.

use crate::origin::Origin;
use crate::refusal::{Reason, Refusal};

/// How deep the structured tree of one function may nest.
pub(crate) const TREE_DEPTH: u32 = 1024;

/// Entries of sets and maps one analysis of one function may go through.
pub(crate) const DATA: usize = 1 << 24;

/// Bytes of source one compilation may write.
pub(crate) const OUTPUT: usize = 32 << 20;

/// What is left of one bound.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Left(pub usize);

impl Left {
    /// Take `n`; `false`, and nothing taken, when that much is not left.
    pub(crate) fn take(&mut self, n: usize) -> bool {
        let Some(left) = self.0.checked_sub(n) else {
            return false;
        };
        self.0 = left;
        true
    }

    pub(crate) fn spend(&mut self, n: usize, at: &Origin) -> Result<(), Refusal> {
        if self.take(n) {
            return Ok(());
        }
        Err(Refusal::at(Reason::TooLarge, at.clone()))
    }
}

/// What lowering one compilation may build, shared by every document,
/// function and handler of it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Budget {
    pub blocks: Left,
    pub locals: Left,
    pub statements: Left,
    /// Sites a compilation may number.
    pub sites: usize,
    /// Nodes worked out, steps of the walks that look ahead and entries of
    /// the memos that are copied.
    pub visits: Left,
    /// Execution nodes that may be lowered one inside another.
    pub control: u32,
    /// Uses of macros and collapsed graphs that may be nested.
    pub macros: u32,
}

/// How many documents that use all of their bounds one program may have.
const WHOLE: usize = 8;

/// What is left for a whole program: every document has its own bounds, and
/// all of them together have these.
pub(crate) struct Whole {
    each: Budget,
    left: [Left; 4],
}

impl Budget {
    const fn counted(&self) -> [Left; 4] {
        [self.blocks, self.locals, self.statements, self.visits]
    }
}

impl Whole {
    pub(crate) fn of(each: &Budget) -> Self {
        let left = each
            .counted()
            .map(|left| Left(left.0.saturating_mul(WHOLE)));
        Self { each: *each, left }
    }

    /// The bounds of the next document.
    pub(crate) const fn next(&self) -> Budget {
        self.each
    }

    /// Pay for the document that left `after` of its bounds.
    pub(crate) fn close(&mut self, after: &Budget, at: &Origin) -> Result<(), Refusal> {
        let spent = self.each.counted().into_iter().zip(after.counted());
        for (left, (before, after)) in self.left.iter_mut().zip(spent) {
            left.spend(before.0.saturating_sub(after.0), at)?;
        }
        Ok(())
    }
}

impl Default for Budget {
    fn default() -> Self {
        Self {
            blocks: Left(1 << 16),
            locals: Left(1 << 17),
            statements: Left(1 << 18),
            sites: 1 << 20,
            visits: Left(1 << 20),
            control: 512,
            macros: 128,
        }
    }
}

#[cfg(test)]
mod tests;
