//! The nodes that decide which way execution goes, how many times and when.

use super::{Builtin, DataType, Pin};

/// Fewest and most outputs of a node whose author decides how many it has.
pub const OUTPUTS: std::ops::RangeInclusive<u8> = 2..=32;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Flow {
    /// Runs each output in turn.
    Sequence(u8),
    /// Runs its body once for each whole number of a range.
    For,
    /// Runs its body while a condition holds.
    While,
    /// Runs its body once for each item of a collection of the type.
    Each(DataType),
    /// Continues by the output of the first case equal to a value.
    Match(DataType, u8),
    /// Faults when a condition does not hold.
    Assert,
    /// Always faults.
    Fail,
    /// Lets execution through while it is open. Whether it starts open.
    Gate(bool),
    /// Lets execution through once. Whether it starts closed.
    Once(bool),
    /// Lets execution through a number of times.
    Times,
    /// Goes out by one output and then the other.
    Flip,
    /// Goes out by a different output each time.
    Multi(u8),
    /// Continues after some seconds without another arrival.
    Retrigger,
}

impl Flow {
    /// One of each, as they are offered before their author changes them.
    pub const OFFERED: [Self; 14] = [
        Self::Sequence(2),
        Self::For,
        Self::While,
        Self::Match(DataType::Integer, 2),
        Self::Match(DataType::Text, 2),
        Self::Match(DataType::Builtin(Builtin::StringName), 2),
        Self::Assert,
        Self::Fail,
        Self::Gate(true),
        Self::Once(false),
        Self::Times,
        Self::Flip,
        Self::Multi(2),
        Self::Retrigger,
    ];

    /// Whether the node exists with the type and the number of outputs given.
    pub fn is_valid(self) -> bool {
        match self {
            Self::Sequence(count) | Self::Multi(count) => OUTPUTS.contains(&count),
            Self::Match(ty, count) => OUTPUTS.contains(&count) && Self::compares(ty),
            Self::Each(ty) => {
                matches!(ty, DataType::List(_) | DataType::Set(_) | DataType::Map(..))
            }
            _ => true,
        }
    }

    /// Whether a switch can be made on values of `ty`.
    pub const fn compares(ty: DataType) -> bool {
        matches!(
            ty,
            DataType::Integer | DataType::Text | DataType::Builtin(Builtin::StringName)
        )
    }

    /// How many outputs the author gave it, where that is theirs to decide.
    pub const fn count(self) -> Option<u8> {
        match self {
            Self::Sequence(count) | Self::Multi(count) | Self::Match(_, count) => Some(count),
            _ => None,
        }
    }

    /// The same node with `count` outputs, where it can have them.
    pub fn counting(self, count: u8) -> Option<Self> {
        let changed = match self {
            Self::Sequence(_) => Self::Sequence(count),
            Self::Multi(_) => Self::Multi(count),
            Self::Match(ty, _) => Self::Match(ty, count),
            _ => return None,
        };
        changed.is_valid().then_some(changed)
    }

    /// Whether what follows `out` comes back to this node when it ends: every
    /// output of a sequence but the last, and the body of a loop.
    pub fn holds(self, out: Pin) -> bool {
        match (self, out) {
            (Self::Sequence(count), Pin::Slot(at)) => at.saturating_add(1) < count,
            (Self::For | Self::While | Self::Each(_), Pin::Body) => true,
            _ => false,
        }
    }

    /// Whether some output of this node comes back to it.
    pub const fn returns(self) -> bool {
        matches!(
            self,
            Self::Sequence(_) | Self::For | Self::While | Self::Each(_)
        )
    }

    /// Whether it remembers something from one arrival to the next, which
    /// only an instance of a class can keep.
    pub const fn keeps(self) -> bool {
        matches!(
            self,
            Self::Gate(_) | Self::Once(_) | Self::Times | Self::Flip | Self::Multi(_)
        )
    }

    /// Whether execution that arrives at `way_in` can go out by `out`.
    pub const fn leads(self, way_in: Pin, out: Pin) -> bool {
        match way_in {
            Pin::Open | Pin::Close | Pin::Toggle | Pin::Reset => false,
            Pin::Break => matches!(out, Pin::Completed),
            _ => true,
        }
    }

    /// The ways out of one way in, when it does not lead to all of them.
    pub fn ways_out(self, way_in: Pin) -> Option<Vec<Pin>> {
        match way_in {
            Pin::Open | Pin::Close | Pin::Toggle | Pin::Reset => Some(Vec::new()),
            Pin::Break => Some(Vec::from([Pin::Completed])),
            _ => None,
        }
    }

    /// Whether execution that arrives at `way_in` may end at this node.
    pub const fn ends(self, way_in: Pin) -> bool {
        match self {
            Self::Gate(_) | Self::Once(_) | Self::Times | Self::Multi(_) => true,
            Self::Fail => false,
            _ => matches!(way_in, Pin::Reset),
        }
    }

    pub const fn category(self) -> &'static str {
        match self {
            Self::Retrigger => "Async",
            Self::Assert | Self::Fail => "Debug",
            _ => "Flow",
        }
    }

    pub const fn title(self) -> &'static str {
        match self {
            Self::Sequence(_) => "Sequence",
            Self::For => "For Loop",
            Self::While => "While Loop",
            Self::Each(_) => "For Each",
            Self::Match(..) => "Switch",
            Self::Assert => "Assert",
            Self::Fail => "Fail",
            Self::Gate(true) => "Gate",
            Self::Gate(false) => "Gate (Starts Closed)",
            Self::Once(false) => "Do Once",
            Self::Once(true) => "Do Once (Starts Closed)",
            Self::Times => "Do N",
            Self::Flip => "Flip Flop",
            Self::Multi(_) => "Multi Gate",
            Self::Retrigger => "Retriggerable Delay",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Sequence(_) => {
                "Runs each output in order, the next one when everything after the last has ended. A wait in one holds the rest back; emit a signal to start work without waiting for it."
            }
            Self::For => {
                "Runs Body once for each number from First up to Last, without Last. Faults when Step is zero. The bounds are worked out once. A wait in Body holds the next turn back."
            }
            Self::While => {
                "Runs Body again while Condition holds, and asks before each turn. Nothing stops a loop that never ends. A wait in Body holds the next turn back."
            }
            Self::Each(_) => {
                "Runs Body once for each item, in order, over the collection as it was on arrival. A wait in Body holds the next turn back."
            }
            Self::Match(..) => {
                "Continues through the first case equal to Value, or through Default."
            }
            Self::Assert => "Continues when Condition holds. Otherwise it faults with Message.",
            Self::Fail => "Faults with Message: nothing after it runs.",
            Self::Gate(_) => {
                "Lets execution through while it is open. Open, Close and Toggle change it; Reset leaves it as it started."
            }
            Self::Once(_) => "Lets execution through once, until Reset.",
            Self::Times => {
                "Lets execution through N times, until Reset. Count is how many times it has."
            }
            Self::Flip => "Goes out by A, then by B, and so on. Reset makes A next.",
            Self::Multi(_) => {
                "Goes out by a different output each time: in order, or at random without repeating. It stops after the last unless Loop."
            }
            Self::Retrigger => {
                "Continues after the given seconds. Arriving again before that starts the time over. Also known as debounce."
            }
        }
    }
}
