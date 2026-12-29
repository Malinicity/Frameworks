//! Values the world hands out by reference and writes again only once it alone holds them, so
//! that whoever keeps one goes on reading what it was given.

use std::collections::VecDeque;
use std::rc::Rc;

/// The most values kept of one kind. While that many are all held elsewhere, the world lets go
/// of the one it has kept longest, and makes a new one.
const MOST: usize = 1024;

pub(crate) struct Shared<T> {
    /// In the order they were kept. A value let go at once is found at the back, one let go
    /// after everything kept before it at the front, and the values that live on settle
    /// between them.
    held: VecDeque<Rc<T>>,
}

impl<T> Default for Shared<T> {
    fn default() -> Self {
        Self {
            held: VecDeque::new(),
        }
    }
}

impl<T> Shared<T> {
    /// A value nobody else reads, still saying what it said before, or a new one. It is the
    /// caller's to write until it is kept again.
    pub fn take(&mut self, blank: impl FnOnce() -> T) -> Rc<T> {
        let count = self.held.len();
        // From both ends inwards, so that a full pass looks at every value.
        for inwards in 0..count.div_ceil(2) {
            for at in [count - 1 - inwards, inwards] {
                let free = self
                    .held
                    .get_mut(at)
                    .is_some_and(|held| Rc::get_mut(held).is_some());
                if free && let Some(value) = self.held.remove(at) {
                    return value;
                }
            }
        }
        Rc::new(blank())
    }

    /// Blank the values nobody else reads, so that what they hold is free.
    pub fn release(&mut self, blank: impl Fn(&mut T)) {
        for value in self.held.iter_mut().filter_map(Rc::get_mut) {
            blank(value);
        }
    }

    /// Keep a value taken before, to be written again once nobody else reads it.
    pub fn keep(&mut self, value: &Rc<T>) {
        if self.held.len() >= MOST {
            self.held.pop_front();
        }
        self.held.push_back(Rc::clone(value));
    }
}
