//! Scrolling what has the keyboard into sight: Iced moves the focus and leaves
//! the scrollables around it as they were.

use iced::advanced::widget::Id;
use iced::advanced::widget::operation::{Focusable, Operation, Outcome, Scrollable};
use iced::widget::scrollable::AbsoluteOffset;
use iced::{Rectangle, Vector};

/// A scrollable around what is being walked.
#[derive(Clone, Copy)]
struct Around {
    /// Its place among the scrollables, in the order they are walked.
    at: usize,
    bounds: Rectangle,
    /// How far it is scrolled.
    moved: Vector,
}

/// Finds the focused control, and by how much each scrollable around it has to
/// move for it to be seen. Their state is only reached by a second walk.
#[derive(Default)]
struct Reveal {
    seen: usize,
    around: Vec<Around>,
    entering: Option<Around>,
    moves: Vec<(usize, f32)>,
}

/// The walk that moves them.
struct Move {
    seen: usize,
    moves: Vec<(usize, f32)>,
}

pub(super) fn reveal<T>() -> impl Operation<T> {
    Reveal::default()
}

impl<T> Operation<T> for Reveal {
    fn scrollable(
        &mut self,
        _: Option<&Id>,
        bounds: Rectangle,
        _: Rectangle,
        moved: Vector,
        _: &mut dyn Scrollable,
    ) {
        let at = self.seen;
        self.seen += 1;
        self.entering = Some(Around { at, bounds, moved });
    }

    // A scrollable is walked into right after it says what it is.
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        match self.entering.take() {
            Some(around) => {
                self.around.push(around);
                operate(self);
                self.around.pop();
            }
            None => operate(self),
        }
    }

    fn focusable(&mut self, _: Option<&Id>, bounds: Rectangle, state: &mut dyn Focusable) {
        if !state.is_focused() {
            return;
        }
        // Where the control is in the content of the scrollable at hand.
        let mut at = bounds.y;
        for around in self.around.iter().rev() {
            let top = around.bounds.y + around.moved.y;
            let below = at + bounds.height - (top + around.bounds.height);
            // One too tall to be seen whole shows its top.
            let by = if at < top {
                at - top
            } else {
                below.max(0.0).min(at - top)
            };
            if by != 0.0 {
                self.moves.push((around.at, by));
            }
            at -= around.moved.y + by;
        }
    }

    fn finish(&self) -> Outcome<T> {
        if self.moves.is_empty() {
            return Outcome::None;
        }
        Outcome::Chain(Box::new(Move {
            seen: 0,
            moves: self.moves.clone(),
        }))
    }
}

impl<T> Operation<T> for Move {
    fn scrollable(
        &mut self,
        _: Option<&Id>,
        bounds: Rectangle,
        content: Rectangle,
        _: Vector,
        state: &mut dyn Scrollable,
    ) {
        if let Some((_, by)) = self.moves.iter().find(|(at, _)| *at == self.seen) {
            state.scroll_by(AbsoluteOffset { x: 0.0, y: *by }, bounds, content);
        }
        self.seen += 1;
    }

    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation<T>)) {
        operate(self);
    }
}
