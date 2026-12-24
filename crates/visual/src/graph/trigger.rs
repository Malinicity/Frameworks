//! What the breakpoint of a node does when execution reaches it: whether it is
//! on, what it asks, how often it counts and what it writes instead of
//! stopping.
//!
//! The game holds none of this. The debugger reads values the stopped function
//! already holds and decides, so nothing is run again to ask a question.

use super::{DataType, Float, MAX_TEXT, Pin, SymbolId};

/// The most values one message writes.
pub const MAX_LOGGED: usize = 8;

/// Whether a condition or a message can read a value of `ty`: the ones a
/// stopped function holds as one word or one byte.
pub const fn can_be_read(ty: DataType) -> bool {
    matches!(ty, DataType::Integer | DataType::Float | DataType::Boolean)
}

/// A value of the function the node is in.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Watched {
    /// What an output of the node with this number gave.
    Output { node: usize, pin: Pin },
    /// A local variable of the function.
    Variable(SymbolId),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Compare {
    Equal,
    Different,
    Less,
    AtMost,
    Greater,
    AtLeast,
}

impl Compare {
    pub const ALL: [Self; 6] = [
        Self::Equal,
        Self::Different,
        Self::Less,
        Self::AtMost,
        Self::Greater,
        Self::AtLeast,
    ];

    pub const fn sign(self) -> &'static str {
        match self {
            Self::Equal => "==",
            Self::Different => "!=",
            Self::Less => "<",
            Self::AtMost => "<=",
            Self::Greater => ">",
            Self::AtLeast => ">=",
        }
    }

    pub fn of(sign: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|held| held.sign() == sign)
    }

    /// Whether it asks only if two values are the same, which is all that can
    /// be asked of a boolean.
    pub const fn only_sameness(self) -> bool {
        matches!(self, Self::Equal | Self::Different)
    }
}

/// A value of one of the types that can be read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Constant {
    Integer(i64),
    Float(Float),
    Boolean(bool),
}

impl Constant {
    pub const fn ty(self) -> DataType {
        match self {
            Self::Integer(_) => DataType::Integer,
            Self::Float(_) => DataType::Float,
            Self::Boolean(_) => DataType::Boolean,
        }
    }

    /// What `text` says as a value of `ty`; none for another type and for
    /// text that is not one.
    pub fn parse(ty: DataType, text: &str) -> Option<Self> {
        let text = text.trim();
        match ty {
            DataType::Integer => text.parse().ok().map(Self::Integer),
            DataType::Float => text.parse().ok().and_then(Float::new).map(Self::Float),
            DataType::Boolean => text.parse().ok().map(Self::Boolean),
            _ => None,
        }
    }

    pub fn written(self) -> String {
        match self {
            Self::Integer(held) => held.to_string(),
            Self::Float(held) => held.get().to_string(),
            Self::Boolean(held) => held.to_string(),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Condition {
    pub value: Watched,
    pub compare: Compare,
    pub against: Constant,
}

impl Condition {
    /// Whether it asks something its type answers.
    pub const fn admits(&self) -> bool {
        !matches!(self.against, Constant::Boolean(_)) || self.compare.only_sameness()
    }

    /// Whether `read` satisfies it; none when it is of another type.
    pub fn holds(&self, read: Constant) -> Option<bool> {
        use std::cmp::Ordering::{Equal, Greater, Less};
        let order = match (read, self.against) {
            (Constant::Integer(left), Constant::Integer(right)) => Some(left.cmp(&right)),
            (Constant::Float(left), Constant::Float(right)) => left.get().partial_cmp(&right.get()),
            (Constant::Boolean(left), Constant::Boolean(right)) => Some(left.cmp(&right)),
            // A number that is not one is read, and equals nothing.
            _ => return None,
        };
        Some(match self.compare {
            Compare::Equal => order == Some(Equal),
            Compare::Different => order != Some(Equal),
            Compare::Less => order == Some(Less),
            Compare::AtMost => matches!(order, Some(Less | Equal)),
            Compare::Greater => order == Some(Greater),
            Compare::AtLeast => matches!(order, Some(Greater | Equal)),
        })
    }
}

/// Which of the times a breakpoint is reached, with its condition true, it
/// acts on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Hits {
    /// Only that time.
    Exactly(u32),
    /// That time and every one after it.
    From(u32),
    /// Every time that is a multiple of it.
    Every(u32),
}

impl Hits {
    pub const fn number(self) -> u32 {
        match self {
            Self::Exactly(held) | Self::From(held) | Self::Every(held) => held,
        }
    }

    /// Whether the time numbered `count`, from 1, is one it acts on.
    pub fn admits(self, count: u64) -> bool {
        let wanted = u64::from(self.number());
        match self {
            Self::Exactly(_) => count == wanted,
            Self::From(_) => count >= wanted,
            Self::Every(_) => wanted > 0 && count.is_multiple_of(wanted),
        }
    }
}

/// What a logpoint writes: its text, followed by each value with its name.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Message {
    pub text: Box<str>,
    pub values: Vec<Watched>,
}

/// What the breakpoint of a node does. It counts only while the node has one.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Trigger {
    /// Kept, and not stopped at.
    pub off: bool,
    pub condition: Option<Condition>,
    pub hits: Option<Hits>,
    /// With one the game is not stopped: the message is written instead.
    pub log: Option<Message>,
}

/// A breakpoint that stops every time.
pub(super) static PLAIN: Trigger = Trigger {
    off: false,
    condition: None,
    hits: None,
    log: None,
};

impl Trigger {
    /// What it keeps in a node: nothing when it stops every time.
    pub fn boxed(self) -> Option<Box<Self>> {
        (self != PLAIN).then(|| Box::new(self))
    }

    /// Every value it reads.
    pub fn reads(&self) -> impl Iterator<Item = Watched> {
        let asked = self.condition.map(|held| held.value);
        let written = self.log.iter().flat_map(|held| &held.values);
        asked.into_iter().chain(written.copied())
    }

    /// Whether it is within its bounds and asks what can be asked.
    pub fn admit(&self) -> bool {
        let asks = self.condition.is_none_or(|held| held.admits());
        let counts = self.hits.is_none_or(|held| held.number() > 0);
        let writes = self.log.as_ref().is_none_or(|held| {
            held.text.chars().count() <= MAX_TEXT && held.values.len() <= MAX_LOGGED
        });
        asks && counts && writes
    }

    /// The same with each value it reads replaced by what `map` says. A
    /// condition whose value `map` drops is taken out, and so is the value of
    /// a message; either turns the breakpoint off, so that a copy never stops
    /// where the original would not have.
    #[must_use]
    pub fn mapped(mut self, map: impl Fn(Watched) -> Option<Watched>) -> Self {
        let mut lost = false;
        if let Some(mut condition) = self.condition.take() {
            match map(condition.value) {
                Some(value) => {
                    condition.value = value;
                    self.condition = Some(condition);
                }
                None => lost = true,
            }
        }
        if let Some(log) = &mut self.log {
            let before = log.values.len();
            log.values = log.values.iter().filter_map(|held| map(*held)).collect();
            lost |= log.values.len() < before;
        }
        self.off |= lost;
        self
    }

    /// The same away from the nodes around it: what names one of them is let
    /// go, because a copy has other ones.
    #[must_use]
    pub(crate) fn portable(self) -> Self {
        self.mapped(|held| matches!(held, Watched::Variable(_)).then_some(held))
    }

    /// The same with the identities of variables and pins replaced.
    #[must_use]
    pub(crate) fn renamed(self, rename: &impl Fn(SymbolId) -> SymbolId) -> Self {
        self.mapped(|held| {
            Some(match held {
                Watched::Variable(id) => Watched::Variable(rename(id)),
                Watched::Output {
                    node,
                    pin: Pin::Port(id),
                } => Watched::Output {
                    node,
                    pin: Pin::Port(rename(id)),
                },
                other => other,
            })
        })
    }
}
