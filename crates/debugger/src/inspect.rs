//! What a Debug build of the game says of its ability systems while the
//! inspector is shown. The debugger writes in the table of the game whether it
//! is shown and which system is asked for; the game writes a bounded, detached
//! reading there at a safe point of its own, and counts what did not fit.

use crate::waits::word;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Whether it is shown, the instance asked for, the bytes of room for the
/// reading, how many times it was written (odd while it is), its length and
/// the node of the system read.
pub(crate) const HEADER: usize = 48;
/// A table that says it holds more than this is not one.
const MOST: u64 = 1 << 20;

/// What the interface asks of the inspector of one game.
#[derive(Debug, Default)]
pub struct Inspecting {
    shown: AtomicBool,
    instance: AtomicU64,
}

impl Inspecting {
    /// Whether the inspector is on screen, and the instance whose ability
    /// system it is to show, 0 for the first there is.
    pub fn ask(&self, shown: bool, instance: u64) {
        self.instance.store(instance, Ordering::Release);
        self.shown.store(shown, Ordering::Release);
    }

    pub fn asked(&self) -> (bool, u64) {
        let shown = self.shown.load(Ordering::Acquire);
        (shown, self.instance.load(Ordering::Acquire))
    }
}

/// A list of an ability system.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Part {
    Attributes,
    Effects,
    Grants,
    Cooldowns,
    Tags,
    Scopes,
    Receipts,
}

impl Part {
    pub const ALL: [Self; 7] = [
        Self::Attributes,
        Self::Effects,
        Self::Grants,
        Self::Cooldowns,
        Self::Tags,
        Self::Scopes,
        Self::Receipts,
    ];

    /// The letter its rows begin with.
    const fn code(self) -> &'static str {
        match self {
            Self::Attributes => "A",
            Self::Effects => "E",
            Self::Grants => "G",
            Self::Cooldowns => "C",
            Self::Tags => "T",
            Self::Scopes => "W",
            Self::Receipts => "R",
        }
    }

    fn of(code: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|part| part.code() == code)
    }
}

/// The rows of one list, and how many did not fit.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Listing {
    pub rows: Vec<Vec<String>>,
    pub left_out: u64,
}

/// One ability system of the game, by the identity of its node.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AbilitySystem {
    pub node: u64,
    pub name: String,
}

/// A reading of the game, detached from it.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Inspection {
    /// The node of the system the lists are of; 0 when the instance asked for
    /// has none.
    pub shown: u64,
    pub systems: Vec<AbilitySystem>,
    pub systems_left_out: u64,
    listings: [Listing; 7],
}

impl Inspection {
    pub fn listing(&self, part: Part) -> Option<&Listing> {
        let at = Part::ALL.iter().position(|held| *held == part)?;
        self.listings.get(at)
    }

    fn listing_mut(&mut self, part: Part) -> Option<&mut Listing> {
        let at = Part::ALL.iter().position(|held| *held == part)?;
        self.listings.get_mut(at)
    }
}

/// What takes a reading each time the game wrote another.
pub type InspectionSink = Box<dyn FnMut(Inspection) + Send>;

/// The count of writes and the length of the reading of a table with this
/// header, when a whole one is there.
pub(crate) fn written(header: &[u8]) -> Option<(u64, usize)> {
    let capacity = word(header, 16).filter(|held| (1..=MOST).contains(held))?;
    let sequence = word(header, 24).filter(|held| held % 2 == 0 && *held > 0)?;
    let length = word(header, 32).filter(|held| *held <= capacity)?;
    Some((sequence, usize::try_from(length).ok()?))
}

/// The reading in `text`, a line for each row: the letter of its list and its
/// cells, apart at tabs.
pub(crate) fn decode(header: &[u8], text: &[u8]) -> Option<Inspection> {
    let mut found = Inspection {
        shown: word(header, 40)?,
        ..Inspection::default()
    };
    for line in String::from_utf8_lossy(text).lines() {
        let mut cells = line.split('\t');
        match cells.next()? {
            "S" => {
                let node = cells.next()?.parse().ok()?;
                let name = String::from(cells.next()?);
                found.systems.push(AbilitySystem { node, name });
            }
            "+" => {
                let code = cells.next()?;
                let count = cells.next()?.parse().ok()?;
                if code == "S" {
                    found.systems_left_out = count;
                } else {
                    found.listing_mut(Part::of(code)?)?.left_out = count;
                }
            }
            code => {
                let row = cells.map(String::from).collect();
                found.listing_mut(Part::of(code)?)?.rows.push(row);
            }
        }
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::{Inspecting, Part, decode, written};

    fn header(words: [u64; 6]) -> Vec<u8> {
        words.iter().flat_map(|word| word.to_le_bytes()).collect()
    }

    #[test]
    fn a_reading_keeps_its_rows_and_what_was_left_out_of_it() {
        let text = b"S\t41\tHero\nS\t42\tFoe\n+\tS\t3\nA\tHealth\t100\t75\n+\tR\t9\n";
        let held = header([1, 0, 64, 2, text.len() as u64, 41]);
        assert_eq!(written(&held), Some((2, text.len())));
        let found = decode(&held, text);
        assert!(found.is_some());
        let found = match found {
            Some(found) => found,
            None => return,
        };
        assert_eq!(found.shown, 41);
        let names: Vec<&str> = found.systems.iter().map(|held| &*held.name).collect();
        assert_eq!(names, ["Hero", "Foe"]);
        assert_eq!(found.systems_left_out, 3);
        let rows = found
            .listing(Part::Attributes)
            .map(|held| held.rows.clone());
        let expected = vec![vec!["Health".into(), "100".into(), "75".into()]];
        assert_eq!(rows, Some(expected));
        let receipts = found.listing(Part::Receipts);
        assert_eq!(receipts.map(|held| held.left_out), Some(9));
    }

    #[test]
    fn a_table_being_written_or_saying_too_much_is_not_read() {
        // Never written, being written, and longer than its room.
        for words in [
            [1, 0, 64, 0, 0, 0],
            [1, 0, 64, 3, 4, 0],
            [1, 0, 64, 4, 65, 0],
        ] {
            assert_eq!(written(&header(words)), None, "{words:?}");
        }
    }

    #[test]
    fn what_is_asked_is_what_was_last_said() {
        let asked = Inspecting::default();
        assert_eq!(asked.asked(), (false, 0));
        asked.ask(true, 7);
        assert_eq!(asked.asked(), (true, 7));
    }
}
