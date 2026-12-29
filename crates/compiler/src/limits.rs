//! Bounds on what one compilation may build or walk. Work is paid for before
//! it is done, so a document past a bound is refused instead of exhausting
//! the memory or the stack of the thread that compiles it.

use crate::origin::Origin;
use crate::refusal::{Reason, Refusal};

/// Which bound a refused program passed.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Bound {
    Documents,
    Source,
    Nesting,
    Analysis,
    Frame,
    Values,
    Blocks,
    Locals,
    Statements,
    Sites,
    Visits,
    Chain,
    Macros,
}

/// What every message of a bound starts with.
macro_rules! past {
    ($what:literal) => {
        concat!("The program exceeds a limit of the compiler: ", $what)
    };
}

impl Bound {
    /// The bound that was passed and how much it allows.
    pub const fn message(self) -> &'static str {
        match self {
            Self::Documents => past!("it is made of more than 256 documents."),
            Self::Source => past!("its generated source is larger than 32 MiB."),
            Self::Nesting => past!(
                "a function nests more than 1024 levels of branches and loops. Move part of it into a function of its own."
            ),
            Self::Analysis => past!(
                "one function has too many values alive across too many paths to be analysed (16,777,216 entries). Move part of it into functions of their own."
            ),
            Self::Frame => past!(
                "one function or event keeps more values than its stack frame may hold (256 KiB by the compiler's estimate). Move part of it into functions of their own."
            ),
            Self::Values => {
                past!("a value is worked out through more than 400 pure nodes in a row.")
            }
            Self::Blocks => past!(
                "one document needs more than 65,536 basic blocks (8 times that for the whole program)."
            ),
            Self::Locals => past!(
                "one document needs more than 131,072 values held (8 times that for the whole program). An event that waits holds them again for each wait: move steps between waits into functions."
            ),
            Self::Statements => past!(
                "one document needs more than 262,144 statements (8 times that for the whole program)."
            ),
            Self::Sites => past!("more than 1,048,576 places have to be told apart."),
            Self::Visits => past!(
                "one document takes more than 1,048,576 steps to work out (8 times that for the whole program). Move part of it into functions."
            ),
            Self::Chain => past!(
                "more than 512 execution nodes follow one another. Move part of the chain into a function."
            ),
            Self::Macros => past!("macros or collapsed graphs are nested more than 128 deep."),
        }
    }
}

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

    pub(crate) fn spend(&mut self, n: usize, at: &Origin, of: Bound) -> Result<(), Refusal> {
        if self.take(n) {
            return Ok(());
        }
        Err(Refusal::at(Reason::TooLarge(of), at.clone()))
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
        let bounds = [
            Bound::Blocks,
            Bound::Locals,
            Bound::Statements,
            Bound::Visits,
        ];
        for ((left, of), (before, after)) in self.left.iter_mut().zip(bounds).zip(spent) {
            left.spend(before.0.saturating_sub(after.0), at, of)?;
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
