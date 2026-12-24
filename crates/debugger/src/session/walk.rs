//! Where a step by operations ends, as a matter of what each line it arrives
//! at is code of. A macro is no call: a use of one is stopped at before its
//! first node, stepped over whole or gone into, and stepped out of to what
//! follows it.

use crate::{Operation, Step};

/// What the step runs to.
#[derive(Debug)]
enum Goal {
    /// The first operation.
    Any,
    /// One that shares no node with this, or was written through other uses.
    Past(Option<Operation>),
    /// One not written through these uses.
    Outside(Vec<u32>),
    /// Only what a caller has.
    Caller,
}

#[derive(Debug)]
pub(super) struct Walk {
    goal: Goal,
    /// The uses the position last stopped or passed at is inside of.
    inside: Vec<u32>,
    /// A function returned to its caller, whose operation is under way.
    returned: bool,
}

impl Walk {
    /// A step `how` from the line of `from`, stopped at a use when
    /// `use_depth` says so.
    pub(super) fn new(how: Step, from: Option<&Operation>, use_depth: Option<usize>) -> Self {
        let through = from.map_or_else(Vec::new, |from| from.through.clone());
        let level = use_depth.map_or(through.len(), |depth| depth.min(through.len()));
        let outer = |uses: usize| through.iter().take(uses).copied().collect::<Vec<_>>();
        let goal = match how {
            // At a use: over all of it.
            Step::Over if level < through.len() => Goal::Outside(outer(level + 1)),
            Step::Out if level > 0 => Goal::Outside(outer(level)),
            Step::Out => Goal::Caller,
            Step::Over | Step::Into => Goal::Past(from.cloned()),
        };
        Self {
            goal,
            inside: outer(level),
            returned: false,
        }
    }

    /// Whether the step goes on where the activation it is in cannot: over a
    /// wait, to its continuation. A step out of a function does not.
    pub(super) fn goes_on(&self) -> bool {
        !matches!(self.goal, Goal::Caller)
    }

    /// The step went into a function.
    pub(super) fn entered(&mut self) {
        self.goal = Goal::Any;
        self.inside.clear();
    }

    /// The step went back to a caller.
    pub(super) fn returned(&mut self) {
        self.returned = true;
    }

    /// The step is at a line of `to`, or of no operation. `None` goes on;
    /// otherwise it ends here, at a use when the value says how deep.
    pub(super) fn arrive(&mut self, to: Option<&Operation>) -> Option<Option<usize>> {
        if std::mem::take(&mut self.returned) {
            // What the caller was doing when it called is not a stop again.
            self.goal = to.map_or(Goal::Any, |to| Goal::Past(Some(to.clone())));
            self.inside = to.map_or_else(Vec::new, |to| to.through.clone());
            return None;
        }
        let to = to?;
        let done = match &self.goal {
            Goal::Any => true,
            Goal::Past(from) => from.as_ref().is_none_or(|from| {
                from.through != to.through || !from.nodes.iter().any(|held| to.nodes.contains(held))
            }),
            Goal::Outside(uses) => !to.through.starts_with(uses),
            Goal::Caller => false,
        };
        done.then(|| {
            let shared = self.inside.iter().zip(&to.through);
            let common = shared.take_while(|(left, right)| left == right).count();
            (to.through.len() > common).then_some(common)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::Walk;
    use crate::{Operation, Step};

    fn at(through: &[u32], nodes: &[u32]) -> Operation {
        Operation {
            through: through.to_vec(),
            nodes: nodes.to_vec(),
        }
    }

    #[test]
    fn a_step_leaves_the_node_however_its_lines_are_shared() {
        let mut walk = Walk::new(Step::Over, Some(&at(&[], &[1, 2])), None);
        assert_eq!(walk.arrive(Some(&at(&[], &[2]))), None);
        assert_eq!(walk.arrive(None), None);
        assert_eq!(walk.arrive(Some(&at(&[], &[3]))), Some(None));
    }

    #[test]
    fn a_use_is_stopped_at_then_gone_over_whole() {
        let mut walk = Walk::new(Step::Over, Some(&at(&[], &[1])), None);
        assert_eq!(walk.arrive(Some(&at(&[7, 8], &[2]))), Some(Some(0)));
        let mut over = Walk::new(Step::Over, Some(&at(&[7, 8], &[2])), Some(0));
        assert_eq!(over.arrive(Some(&at(&[7], &[3]))), None);
        assert_eq!(over.arrive(Some(&at(&[9], &[2]))), Some(Some(0)));
    }

    #[test]
    fn a_step_out_of_a_use_ends_at_what_follows_it() {
        let mut walk = Walk::new(Step::Out, Some(&at(&[7, 8], &[2])), None);
        assert_eq!(walk.arrive(Some(&at(&[7, 8], &[3]))), None);
        assert_eq!(walk.arrive(Some(&at(&[7], &[4]))), Some(None));
    }

    #[test]
    fn what_a_caller_was_doing_is_not_a_stop_again() {
        for how in [Step::Out, Step::Over] {
            let mut walk = Walk::new(how, Some(&at(&[], &[1])), None);
            walk.returned();
            assert_eq!(walk.arrive(Some(&at(&[], &[5]))), None);
            assert_eq!(walk.arrive(Some(&at(&[], &[5]))), None);
            assert_eq!(walk.arrive(Some(&at(&[], &[6]))), Some(None));
        }
    }
}
