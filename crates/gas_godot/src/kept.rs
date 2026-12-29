//! Objects handed to the engine by reference and written again only once nobody but the list
//! that kept them holds them, so that whoever keeps one goes on reading what it was told: the
//! arguments of cues, the notices of signals and the grants the network asks to run.

use godot::classes::RefCounted;
use godot::obj::{Bounds, Inherits, bounds};
use godot::prelude::*;

/// The most values kept of one kind. Past that many held elsewhere at once, a value is made
/// for the telling and not kept.
const MOST: usize = 1024;

/// A class whose values are kept to be written again.
pub(crate) trait Reused:
    GodotClass + Inherits<RefCounted> + Bounds<Declarer = bounds::DeclUser>
{
    /// Whether a list of kept values holds it.
    fn listed(&self) -> bool;
    fn list(&mut self);
    /// Let go of what it names: nobody reads it, and it would hold that while it waits.
    fn forget(&mut self);
}

/// How many handles hold the value `value` names, the one asked through among them.
fn holders<T: Reused>(value: &Gd<T>) -> i32 {
    // The copy asked for the count is a holder of its own while it is asked.
    value.clone().upcast::<RefCounted>().get_reference_count() - 1
}

/// The values of one kind that have been told.
pub(crate) struct Kept<T: Reused> {
    held: Vec<Gd<T>>,
    /// Where the last one taken stands: the likeliest to be free again.
    last: usize,
}

impl<T: Reused> Default for Kept<T> {
    fn default() -> Self {
        Self {
            held: Vec::new(),
            last: 0,
        }
    }
}

impl<T: Reused> Kept<T> {
    /// A value nobody else reads, still saying what it said before, or a new one of `blank`.
    pub fn take(&mut self, blank: impl FnOnce() -> Gd<T>) -> Gd<T> {
        let count = self.held.len();
        for offset in 0..count {
            let at = (self.last + offset) % count;
            if let Some(value) = self.held.get(at).filter(|value| holders(value) == 1) {
                self.last = at;
                return value.clone();
            }
        }
        let mut made = blank();
        if count < MOST {
            made.bind_mut().list();
            self.last = count;
            self.held.push(made.clone());
        }
        made
    }
}

/// Let a handle go. When it was the last one outside the list of kept values, the value lets
/// go of what it named, which would else live as long as the value waits.
pub(crate) fn release<T: Reused>(mut value: Gd<T>) {
    if holders(&value) <= 2 && value.bind().listed() {
        value.bind_mut().forget();
    }
}
