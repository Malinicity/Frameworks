#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct NodeId(pub(super) usize);

impl NodeId {
    pub const fn number(self) -> usize {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct EdgeId(pub(super) u64);

impl EdgeId {
    pub const fn number(self) -> u64 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Position {
    x: i32,
    y: i32,
}

impl Position {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }

    pub const fn x(self) -> i32 {
        self.x
    }

    pub const fn y(self) -> i32 {
        self.y
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ValueType {
    Execution,
    Float,
    Boolean,
}

impl ValueType {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Execution => "exec",
            Self::Float => "f32",
            Self::Boolean => "bool",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Pin {
    Enter,
    Next,
    Amount,
    Value,
    Left,
    Right,
    Result,
    Condition,
    True,
    False,
}

impl Pin {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Enter | Self::Next => "Exec",
            Self::Amount => "Amount",
            Self::Value => "Value",
            Self::Left => "A",
            Self::Right => "B",
            Self::Result => "Result",
            Self::Condition => "Condition",
            Self::True => "True",
            Self::False => "False",
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Endpoint {
    pub node: NodeId,
    pub pin: Pin,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
    Damage,
    Health,
    Subtract,
    SetHealth,
    Compare,
    Branch,
}

impl Kind {
    pub const ALL: [Self; 6] = [
        Self::Damage,
        Self::Health,
        Self::Subtract,
        Self::SetHealth,
        Self::Compare,
        Self::Branch,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Damage => "On Damage Received",
            Self::Health => "Get Health",
            Self::Subtract => "Subtract",
            Self::SetHealth => "Set Health",
            Self::Compare => "Less or Equal",
            Self::Branch => "Branch",
        }
    }

    pub const fn inputs(self) -> &'static [(Pin, ValueType)] {
        use Pin::{Condition, Enter, Left, Right, Value};
        use ValueType::{Boolean, Execution, Float};
        match self {
            Self::Damage | Self::Health => &[],
            Self::Subtract | Self::Compare => &[(Left, Float), (Right, Float)],
            Self::SetHealth => &[(Enter, Execution), (Value, Float)],
            Self::Branch => &[(Enter, Execution), (Condition, Boolean)],
        }
    }

    pub const fn outputs(self) -> &'static [(Pin, ValueType)] {
        use Pin::{Amount, False, Next, Result, True, Value};
        use ValueType::{Boolean, Execution, Float};
        match self {
            Self::Damage => &[(Next, Execution), (Amount, Float)],
            Self::Health => &[(Value, Float)],
            Self::Subtract => &[(Result, Float)],
            Self::Compare => &[(Result, Boolean)],
            Self::SetHealth => &[(Next, Execution)],
            Self::Branch => &[(True, Execution), (False, Execution)],
        }
    }

    pub fn input_type(self, pin: Pin) -> Option<ValueType> {
        self.inputs()
            .iter()
            .find(|(candidate, _)| *candidate == pin)
            .map(|(_, ty)| *ty)
    }

    pub fn output_type(self, pin: Pin) -> Option<ValueType> {
        self.outputs()
            .iter()
            .find(|(candidate, _)| *candidate == pin)
            .map(|(_, ty)| *ty)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) struct Incoming {
    pub id: EdgeId,
    pub source: Endpoint,
}

#[derive(Debug, Eq, PartialEq)]
pub struct Node {
    pub(super) id: NodeId,
    pub(super) kind: Kind,
    pub(super) title: Option<Box<str>>,
    pub(super) appearance: super::Revision,
    pub(super) position: Position,
    pub(super) incoming: [Option<Incoming>; 2],
}

impl Node {
    pub const fn id(&self) -> NodeId {
        self.id
    }

    pub const fn kind(&self) -> Kind {
        self.kind
    }

    pub fn title(&self) -> &str {
        self.title
            .as_deref()
            .map_or(self.kind.title(), |title| title)
    }

    pub const fn appearance_revision(&self) -> super::Revision {
        self.appearance
    }

    pub const fn position(&self) -> Position {
        self.position
    }

    pub(super) fn slot(&self, pin: Pin) -> Option<usize> {
        self.kind.inputs().iter().position(|(key, _)| *key == pin)
    }
}
