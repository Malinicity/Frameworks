//! How a state with children chooses the one to enter: in the order they are
//! written, by the highest score, or drawn by weight.

use super::TreeState;

/// How a state picks among its children.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TreePick {
    /// The first one the actor meets.
    #[default]
    Ordered,
    /// The one with the highest score; the first of equals.
    Highest,
    /// Drawn with the chances their weights give.
    Weighted,
}

/// The chances of a state among its siblings when they are drawn.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Weight(pub u32);

impl Default for Weight {
    fn default() -> Self {
        Self(1)
    }
}

/// What a state is worth when the highest of its siblings is chosen.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum TreeScore {
    #[default]
    None,
    /// A variable of the tree.
    Variable(u16),
    /// An attribute of the actor, by its row; rows of attributes count from 1.
    Attribute(u32),
}

/// The ways of picking, as their words.
pub const PICKS_OF_CHILD: [(&str, TreePick); 3] = [
    ("in order", TreePick::Ordered),
    ("highest score", TreePick::Highest),
    ("by weight", TreePick::Weighted),
];
/// Where a score comes from, as its words.
pub const SCORES: [&str; 3] = ["none", "variable", "attribute"];

impl TreePick {
    pub fn word(self) -> &'static str {
        let mut picks = PICKS_OF_CHILD.iter();
        let found = picks.find(|(_, held)| *held == self);
        found.map_or("in order", |(word, _)| word)
    }
}

impl TreeScore {
    pub const fn word(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Variable(_) => "variable",
            Self::Attribute(_) => "attribute",
        }
    }

    /// The variable or the row it reads.
    pub fn reads(self) -> u32 {
        match self {
            Self::None => 0,
            Self::Variable(variable) => u32::from(variable),
            Self::Attribute(row) => row,
        }
    }
}

impl TreeState {
    /// Take the score from another place, or from none.
    pub fn pick_score(&mut self, word: &str, variable: u16) -> Result<(), &'static str> {
        self.score = match word {
            "none" => TreeScore::None,
            "variable" => TreeScore::Variable(variable),
            "attribute" => TreeScore::Attribute(1),
            _ => return Err("That part of the state is gone"),
        };
        Ok(())
    }
}
