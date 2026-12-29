//! What a stage finds while it goes on.

use super::{Reason, Refusal, Refusals};

/// What a stage finds while it goes on, so that one compilation tells all it
/// can. A stage that found something is the last one.
#[derive(Default)]
pub(crate) struct Gathered(Vec<Refusal>);

impl Gathered {
    /// Keep `refusal`, unless it was already found: a body is read once for
    /// each class that has it.
    pub fn add(&mut self, refusal: Refusal) {
        if !self.0.contains(&refusal) {
            self.0.push(refusal);
        }
    }

    /// What `done` gave. A refusal is kept and the stage goes on, except one
    /// that leaves nothing else to be checked.
    pub fn keep<T>(&mut self, done: Result<T, Refusal>) -> Result<Option<T>, Refusals> {
        match done {
            Ok(value) => Ok(Some(value)),
            Err(refusal) => {
                let stops = matches!(refusal.reason, Reason::Internal(_) | Reason::TooLarge(_));
                self.add(refusal);
                if stops {
                    self.finish()?;
                }
                Ok(None)
            }
        }
    }

    /// Whether the stage may be followed by the next.
    pub fn finish(&mut self) -> Result<(), Refusals> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(Refusals {
                errors: std::mem::take(&mut self.0),
                warnings: Vec::new(),
            })
        }
    }
}
