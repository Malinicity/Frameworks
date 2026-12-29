//! The row a field of a beat names.

use super::{Answer, Beat, Check, Part, RowRef};
use crate::semantic::content::RowKind;

fn checked(check: &Check) -> Option<(RowKind, &RowRef)> {
    RowKind::of(check.reads()?.0).zip(check.row())
}

impl Beat {
    /// The table and the row a field of the beat names; none for the other fields, and
    /// for an event of the game's own.
    pub fn row_of(&self, part: Part) -> Option<(RowKind, &RowRef)> {
        let (kind, held) = match (self, part) {
            (Self::Do { act, .. }, Part::Key) => RowKind::of(act.reads()?.0).zip(act.row())?,
            (Self::Do { act, .. }, Part::GiveKey) => (RowKind::Item, act.handed()?.0),
            (Self::Branch { checks, .. }, Part::IfKey(row)) => {
                checked(checks.get(usize::from(row))?)?
            }
            (Self::Offer { options }, Part::Answer(at, part)) => {
                let offer = options.get(usize::from(at))?;
                let (checks, row) = match part {
                    Answer::ShownKey(row) => (&offer.shown, row),
                    Answer::UsableKey(row) => (&offer.usable, row),
                    _ => return None,
                };
                checked(checks.get(usize::from(row))?)?
            }
            _ => return None,
        };
        let own = held.number().is_some_and(|number| number < kind.first());
        (!own).then_some((kind, held))
    }

    /// Choose by its name the row a field names.
    pub fn pick_row(&mut self, part: Part, name: &str) -> Result<(), &'static str> {
        let held = match (self, part) {
            (Self::Do { act, .. }, Part::Key) => act.row_mut(),
            (Self::Do { act, .. }, Part::GiveKey) => act.given_mut(),
            (Self::Branch { checks, .. }, Part::IfKey(row)) => {
                checks.get_mut(usize::from(row)).and_then(Check::row_mut)
            }
            (Self::Offer { options }, Part::Answer(at, part)) => {
                let offer = options.get_mut(usize::from(at));
                offer.and_then(|offer| {
                    let (checks, row) = match part {
                        Answer::ShownKey(row) => (&mut offer.shown, row),
                        Answer::UsableKey(row) => (&mut offer.usable, row),
                        _ => return None,
                    };
                    checks.get_mut(usize::from(row)).and_then(Check::row_mut)
                })
            }
            _ => None,
        };
        *held.ok_or("That field names no row")? = RowRef::from(name);
        Ok(())
    }
}
