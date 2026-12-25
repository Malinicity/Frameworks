//! What a state may hold as an effect: one that stays until it is taken and
//! does nothing but grant its tags.

use crate::rows::{float, table, text, whole};
use visual::semantic::{Symbols, TreeState};

const UNKNOWN: &str = "A state holds an effect that is not in the table of effects.";
const MORE: &str =
    "A state holds only an effect that is infinite, does not repeat and only grants tags.";
/// The policy of an effect row that stays.
const INFINITE: i64 = 2;

/// Why the state cannot hold one of its effects.
pub(super) fn refused(symbols: &Symbols, state: &TreeState) -> Option<&'static str> {
    let mut checked = state.effects.iter().map(|name| scoped(symbols, name));
    checked.find_map(Result::err)
}

fn scoped(symbols: &Symbols, name: &str) -> Result<(), &'static str> {
    let several = "A document holds one table of each kind of GAS row.";
    let (structure, held) = table(symbols, "Effect", several)?.ok_or(UNKNOWN)?;
    let row = held.rows.iter().find(|row| *row.name == *name);
    let row = row.ok_or(UNKNOWN)?;
    let wrong = "A field of an effect has the wrong kind of value.";
    let stays = whole(structure, &row.value, "Policy", wrong)? == INFINITE
        && float(structure, &row.value, "Period", wrong)? == 0.0;
    let mut changed = false;
    if let Some((structure, held)) = table(symbols, "Change", several)? {
        for change in &held.rows {
            changed |= text(structure, &change.value, "Effect", wrong)? == name;
        }
    }
    (stays && !changed).then_some(()).ok_or(MORE)
}
