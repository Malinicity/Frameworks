//! Dialogues and state trees name a row of a table by where it stands. When a
//! table gets other rows, what named one goes on naming it.

use super::StructureError;
use crate::semantic::{Act, Beat, Check, Held, Table, TreeScore, TreeTask, TreeValue};

/// Where each row of one kind of table stands now; none once it is gone.
pub(super) struct Moved<'a> {
    kind: &'a str,
    to: Vec<Option<u32>>,
}

impl<'a> Moved<'a> {
    /// A row is the one of its name. A row renamed where it stood, among as many
    /// rows as before, is the same row.
    pub(super) fn new(kind: &'a str, before: &Table, after: &Table) -> Self {
        let held = |table: &Table, name: &str| {
            let mut rows = table.rows.iter();
            rows.position(|row| *row.name == *name)
        };
        let renamed = |at: usize| {
            before.rows.len() == after.rows.len()
                && after
                    .rows
                    .get(at)
                    .is_some_and(|row| held(before, &row.name).is_none())
        };
        let to = before.rows.iter().enumerate().map(|(at, row)| {
            let now = match held(after, &row.name) {
                Some(now) => Some(now),
                None => renamed(at).then_some(at),
            };
            now.and_then(|now| u32::try_from(now).ok())
        });
        Self {
            kind,
            to: to.collect(),
        }
    }

    /// The number that now names what `key` named, read as `reads`.
    fn number(&self, reads: Option<(&str, u32)>, key: u32) -> Result<u32, StructureError> {
        let Some((kind, first)) = reads else {
            return Ok(key);
        };
        if kind != self.kind {
            return Ok(key);
        }
        let at = key.checked_sub(first);
        let at = at.and_then(|at| usize::try_from(at).ok());
        match at.and_then(|at| self.to.get(at)) {
            // It named no row before.
            None => Ok(key),
            Some(Some(now)) => Ok(first.saturating_add(*now)),
            Some(None) => Err(StructureError::RowNamed),
        }
    }

    fn act(&self, act: &mut Act) -> Result<(), StructureError> {
        let reads = match act {
            Act::QuestEvent(_) => Some(("Event", Act::FIRST_EVENT)),
            _ => act.reads(),
        };
        let mut held = act.with(self.number(reads, act.key())?, act.amount());
        if let Some((give, units)) = held.handed() {
            held = held.handing(self.number(held.reads(), give)?, units);
        }
        *act = held;
        Ok(())
    }

    fn check(&self, check: &mut Check) -> Result<(), StructureError> {
        let reads = check.reads();
        match check {
            Check::Always => {}
            Check::Item { key, .. }
            | Check::Quest { key, .. }
            | Check::Attribute { key, .. }
            | Check::Tag { key } => *key = self.number(reads, *key)?,
        }
        Ok(())
    }

    fn value(&self, value: &mut TreeValue) -> Result<(), StructureError> {
        let reads = value.rows();
        match value {
            TreeValue::Attribute(row) | TreeValue::Items(row) | TreeValue::Ready(row) => {
                *row = self.number(reads, *row)?;
            }
            TreeValue::Ratio(of, over) => {
                *of = self.number(reads, *of)?;
                *over = self.number(reads, *over)?;
            }
            TreeValue::Flag(_)
            | TreeValue::Whole(_)
            | TreeValue::Number(_)
            | TreeValue::Place
            | TreeValue::Actor => {}
        }
        Ok(())
    }

    fn task(&self, task: &mut TreeTask) -> Result<(), StructureError> {
        match task {
            TreeTask::Do(act) => self.act(act)?,
            TreeTask::Aim { ability, event, .. } => {
                *ability = self.number(Some(("Ability", 0)), *ability)?;
                *event = self.number(Some(("Tag", 0)), *event)?;
            }
            TreeTask::Wait(_)
            | TreeTask::Game(_)
            | TreeTask::Talk(_)
            | TreeTask::Query(..)
            | TreeTask::Write { .. } => {}
        }
        Ok(())
    }

    /// Every number of a dialogue or of a state tree that stands for a row.
    pub(super) fn follow(&self, what: &mut Held) -> Result<(), StructureError> {
        match what {
            Held::Dialogue(dialogue) => {
                for beat in &mut dialogue.beats {
                    match beat {
                        Beat::Do { act, .. } => self.act(act)?,
                        Beat::Branch { check, .. } => self.check(check)?,
                        Beat::Offer { options } => {
                            for offer in options {
                                self.check(&mut offer.shown)?;
                                self.check(&mut offer.usable)?;
                            }
                        }
                        // The key of an event waited for is the game's, not a row.
                        Beat::Say { .. }
                        | Beat::Ask { .. }
                        | Beat::Wait { .. }
                        | Beat::Event { .. }
                        | Beat::Call { .. } => {}
                    }
                }
            }
            Held::StateTree(tree) => {
                for state in &mut tree.states {
                    self.check(&mut state.asks)?;
                    if let TreeScore::Attribute(row) = &mut state.score {
                        *row = self.number(Some(("Attribute", 1)), *row)?;
                    }
                    for task in &mut state.tasks {
                        self.task(task)?;
                    }
                }
                for held in &mut tree.variables {
                    self.value(&mut held.start)?;
                }
            }
            Held::Table(_)
            | Held::Timeline(_)
            | Held::Query(_)
            | Held::Widget(_)
            | Held::Animation(_) => {}
        }
        Ok(())
    }
}
