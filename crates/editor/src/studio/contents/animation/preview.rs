//! A machine stepped by hand: values are given to its parameters and each step
//! takes the transition that `Animation::winner` states, which is the rule the
//! compiled game goes by. Nothing is saved and no clip is played.

use super::Typed;
use crate::studio::Studio;
use crate::studio::contents::number;
use visual::graph::SymbolId;
use visual::semantic::{Animation, ParameterValue, PartId};

/// What is done to the preview.
#[derive(Clone, Copy, Debug)]
pub enum Try {
    /// Open it, or close it.
    Toggle,
    Flag(PartId, bool),
    /// Whether the clip of the active state has reached its end.
    Ended(bool),
    Step,
    /// Back to the entry state and the starting values.
    Restart,
}

pub struct Preview {
    /// The machine it steps.
    of: SymbolId,
    at: PartId,
    /// The parameters given a value other than the one they start with.
    given: Vec<(PartId, ParameterValue)>,
    pub ended: bool,
    /// What the last step did: nothing before the first.
    pub taken: Option<Option<PartId>>,
}

impl Preview {
    pub fn new(of: SymbolId, machine: &Animation) -> Self {
        Self {
            of,
            at: machine.entry,
            given: Vec::new(),
            ended: false,
            taken: None,
        }
    }

    pub fn is_of(&self, id: SymbolId) -> bool {
        self.of == id
    }

    /// The state it is in; the entry once that one is deleted.
    pub fn active(&self, machine: &Animation) -> PartId {
        match machine.state(self.at) {
            Some(held) => held.id,
            None => machine.entry,
        }
    }

    /// The value the parameter `id` has here.
    pub fn value(&self, machine: &Animation, id: PartId) -> Option<ParameterValue> {
        let start = machine.parameter(id)?.start;
        let given = self.given.iter().find(|(held, _)| *held == id);
        // A parameter that changed its kind is back at its start.
        let fits = given.map(|(_, value)| *value).filter(|value| {
            matches!(value, ParameterValue::Flag(_)) == matches!(start, ParameterValue::Flag(_))
        });
        fits.or(Some(start))
    }

    pub fn give(&mut self, id: PartId, value: ParameterValue) {
        self.given.retain(|(held, _)| *held != id);
        self.given.push((id, value));
    }

    /// Do `what`; closing it is its owner's to do.
    pub fn apply(&mut self, what: Try, machine: &Animation) {
        match what {
            Try::Toggle => {}
            Try::Flag(id, value) => self.give(id, ParameterValue::Flag(value)),
            Try::Ended(ended) => self.ended = ended,
            Try::Step => self.step(machine),
            Try::Restart => *self = Self::new(self.of, machine),
        }
    }

    /// Take the transition the rules state from the active state, if any.
    fn step(&mut self, machine: &Animation) {
        let from = self.active(machine);
        let taken = machine.winner(from, |id| self.value(machine, id), self.ended);
        self.at = taken.map_or(from, |held| held.to);
        self.taken = Some(taken.map(|held| held.id));
        // The state entered plays its clip from the start.
        if taken.is_some() {
            self.ended = false;
        }
    }
}

impl Studio {
    /// The preview of the inspected machine, when it is open.
    pub(in crate::studio) fn machine_preview(&self) -> Option<&Preview> {
        let id = self.content()?.id;
        let held = self.contents.animation.preview.as_ref();
        held.filter(|held| held.is_of(id))
    }

    pub(super) fn try_machine(&mut self, what: Try) {
        let Some(content) = self.content() else {
            return;
        };
        let id = content.id;
        let Some(machine) = content.animation().cloned() else {
            return;
        };
        let kept = self.contents.animation.preview.take();
        let kept = kept.filter(|held| held.is_of(id));
        self.contents.animation.typed = None;
        if matches!(what, Try::Toggle) && kept.is_some() {
            return;
        }
        let mut next = match kept {
            Some(held) => held,
            None => Preview::new(id, &machine),
        };
        next.apply(what, &machine);
        self.contents.animation.preview = Some(next);
    }

    /// Give the preview the number that is typed.
    pub(super) fn try_value(&mut self, part: Typed, id: PartId) {
        let typed = self.contents.animation.typed.take();
        let Some((_, text)) = typed.filter(|(held, _)| *held == part) else {
            return;
        };
        match number(&text) {
            Ok(value) => {
                if let Some(held) = self.contents.animation.preview.as_mut() {
                    held.give(id, ParameterValue::Number(value));
                }
            }
            Err(why) => {
                self.refuse(why);
                self.contents.animation.typed = Some((part, text));
            }
        }
    }
}
