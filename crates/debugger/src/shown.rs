//! What a Debug build of the game wrote of what its frames cannot give: values
//! as text, each under the activation that holds it, and the instances that
//! ran. This reads the table; the game writes it.

use crate::waits::word;
use std::collections::HashMap;

/// The table starts with whether a debugger is there, the values, bytes of each
/// and instances it has room for, and the place next written over.
pub(crate) const HEADER: usize = 40;
/// An instance is its identity, then its class and whether it lives.
const LIFE: usize = 16;
/// The words before the text of a value.
const SLOT: usize = 32;
/// A table that says it holds more than this is not one.
const MOST: u64 = 1 << 12;

/// A value as the game wrote it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Recorded {
    /// How many nodes execution had arrived at.
    pub step: u64,
    pub text: String,
}

/// An instance of a class of the program that ran.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Lived {
    pub instance: u64,
    /// The place of its class among those of the program.
    pub class: u32,
    /// False once the engine says it is freed.
    pub alive: bool,
}

/// What the game had written when it was read.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Shown {
    /// How many nodes execution had arrived at.
    pub steps: u64,
    pub instances: Vec<Lived>,
    values: HashMap<(u64, u32), Recorded>,
}

impl Shown {
    /// Value number `index` of the activation `frame`, when the game holds it.
    pub fn value(&self, frame: u64, index: u32) -> Option<&Recorded> {
        self.values.get(&(frame, index))
    }
}

/// The room of the table: its values, the bytes of each and its instances.
fn room(table: &[u8]) -> Option<(usize, usize, usize)> {
    let said = |at| {
        let held = word(table, at).filter(|held| (1..=MOST).contains(held))?;
        usize::try_from(held).ok()
    };
    Some((said(8)?, said(16)?, said(24)?))
}

/// How many bytes the table with this header has.
pub(crate) fn length(header: &[u8]) -> Option<usize> {
    let (slots, bytes, instances) = room(header)?;
    Some(HEADER + instances * LIFE + slots * (SLOT + bytes))
}

pub(crate) fn decode(table: &[u8]) -> Option<Shown> {
    let (slots, bytes, instances) = room(table)?;
    let mut shown = Shown::default();
    for at in (0..instances).map(|place| HEADER + place * LIFE) {
        let (instance, what) = (word(table, at)?, word(table, at + 8)?);
        if instance != 0 {
            shown.instances.push(Lived {
                instance,
                class: u32::try_from(what >> 1).ok()?,
                alive: what & 1 == 1,
            });
        }
    }
    let values = HEADER + instances * LIFE;
    for at in (0..slots).map(|place| values + place * (SLOT + bytes)) {
        let frame = word(table, at)?;
        if frame == 0 {
            continue;
        }
        let index = u32::try_from(word(table, at + 8)?).ok()?;
        let length = usize::try_from(word(table, at + 24)?).ok()?.min(bytes);
        let text = table.get(at + SLOT..at + SLOT + length)?;
        let recorded = Recorded {
            step: word(table, at + 16)?,
            text: String::from_utf8_lossy(text).into_owned(),
        };
        shown.values.insert((frame, index), recorded);
    }
    Some(shown)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A table with room for two values of 16 bytes and two instances.
    fn table() -> Vec<u8> {
        let mut bytes: Vec<u8> = [1u64, 2, 16, 2, 0, 41, (3 << 1) | 1, 42, 5 << 1]
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .collect();
        for (frame, text) in [(9u64, "\"hi\""), (0, "gone")] {
            let words = [frame, 1, 12, text.len() as u64];
            bytes.extend(words.iter().flat_map(|word| word.to_le_bytes()));
            let mut held = text.as_bytes().to_vec();
            held.resize(16, 0);
            bytes.extend(held);
        }
        bytes
    }

    #[test]
    fn values_are_found_by_activation_and_instances_say_whether_they_live() {
        let table = table();
        assert_eq!(length(&table), Some(table.len()));
        let decoded = decode(&table);
        assert!(decoded.is_some());
        let shown = match decoded {
            Some(shown) => shown,
            None => return,
        };
        let held = shown
            .value(9, 1)
            .map(|held| (held.step, held.text.as_str()));
        assert_eq!(held, Some((12, "\"hi\"")));
        // A place that holds nothing is no value of activation 0.
        assert_eq!(shown.value(0, 1), None);
        assert_eq!(shown.value(9, 0), None);
        let lives: Vec<(u64, u32, bool)> = shown
            .instances
            .iter()
            .map(|held| (held.instance, held.class, held.alive))
            .collect();
        assert_eq!(lives, [(41, 3, true), (42, 5, false)]);
    }

    #[test]
    fn what_is_not_a_table_reads_as_nothing() {
        let mut table = table();
        table.truncate(HEADER);
        assert_eq!(decode(&table), None);
        let endless: Vec<u8> = [0u64, u64::MAX, 16, 2, 0]
            .iter()
            .flat_map(|word| word.to_le_bytes())
            .collect();
        assert_eq!(length(&endless), None);
    }
}
