//! What a tool proposed, and the same done the other way.

use builder::{Replace, Row};

/// What a tool proposed, as this editor keeps and applies it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Batch {
    pub files: Vec<Replace>,
    /// The files that move, with those beside each, and the primary ones as they were asked.
    pub moves: Vec<Row>,
    pub pairs: Vec<(String, String)>,
}

impl Batch {
    /// The same batch done the other way: what was written is put back, and what moved returns,
    /// the last row first.
    pub fn inverse(&self) -> Self {
        // What was written and then moved is found under its new name.
        let files = self.files.iter().rev().map(|held| {
            let row = self.moves.iter().find(|row| row.from == held.path);
            Replace {
                path: row.map_or(&held.path, |row| &row.to).clone(),
                before: held.after.clone(),
                after: held.before.clone(),
            }
        });
        let back = |row: &Row| {
            let written = self.files.iter().find(|held| held.path == row.from);
            let mut back = row.reversed();
            if let Some(held) = written {
                let mut sum = compiler::Fnv::new();
                sum.feed(&held.after);
                back.sum = sum.finish();
                back.size = held.after.len() as u64;
            }
            back
        };
        Self {
            files: files.collect(),
            moves: self.moves.iter().rev().map(back).collect(),
            pairs: self
                .pairs
                .iter()
                .rev()
                .map(|(from, to)| (to.clone(), from.clone()))
                .collect(),
        }
    }
}
