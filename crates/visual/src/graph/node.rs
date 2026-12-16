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
    Text,
}

impl ValueType {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Execution => "exec",
            Self::Float => "f32",
            Self::Boolean => "bool",
            Self::Text => "String",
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
    Message,
    Seconds,
    Completed,
    In,
    Out,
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
            Self::Message => "Message",
            Self::Seconds => "Seconds",
            Self::Completed => "Completed",
            Self::In => "In",
            Self::Out => "Out",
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
    Death,
    Print,
    Constant,
    Add,
    Multiply,
    Boolean,
    Delay,
    Reroute,
    Function,
    Macro,
}

impl Kind {
    pub const ALL: [Self; 16] = [
        Self::Damage,
        Self::Health,
        Self::Subtract,
        Self::SetHealth,
        Self::Compare,
        Self::Branch,
        Self::Death,
        Self::Print,
        Self::Constant,
        Self::Add,
        Self::Multiply,
        Self::Boolean,
        Self::Delay,
        Self::Reroute,
        Self::Function,
        Self::Macro,
    ];

    pub const fn title(self) -> &'static str {
        match self {
            Self::Damage => "On Damage Received",
            Self::Health => "Get Health",
            Self::Subtract => "Subtract (Pure)",
            Self::SetHealth => "Set Health",
            Self::Compare => "Health ≤ 0",
            Self::Branch => "Branch",
            Self::Death => "Handle Death",
            Self::Print => "Print",
            Self::Constant => "Float Constant",
            Self::Add => "Add (Pure)",
            Self::Multiply => "Multiply (Pure)",
            Self::Boolean => "Boolean",
            Self::Delay => "Await Timer",
            Self::Reroute => "Reroute",
            Self::Function => "Function",
            Self::Macro => "Macro",
        }
    }

    pub const fn inputs(self) -> &'static [(Pin, ValueType)] {
        use Pin::{Condition, Enter, In, Left, Message, Right, Seconds, Value};
        use ValueType::{Boolean, Execution, Float, Text};
        match self {
            Self::Damage | Self::Health | Self::Constant | Self::Boolean => &[],
            Self::Subtract | Self::Compare | Self::Add | Self::Multiply => {
                &[(Left, Float), (Right, Float)]
            }
            Self::SetHealth => &[(Enter, Execution), (Value, Float)],
            Self::Branch => &[(Enter, Execution), (Condition, Boolean)],
            Self::Death | Self::Function | Self::Macro => &[(Enter, Execution)],
            Self::Print => &[(Enter, Execution), (Message, Text)],
            Self::Delay => &[(Enter, Execution), (Seconds, Float)],
            Self::Reroute => &[(In, Float)],
        }
    }

    pub const fn outputs(self) -> &'static [(Pin, ValueType)] {
        use Pin::{Amount, Completed, False, Next, Out, Result, True, Value};
        use ValueType::{Boolean, Execution, Float};
        match self {
            Self::Damage => &[(Next, Execution), (Amount, Float)],
            Self::Health | Self::Constant => &[(Value, Float)],
            Self::Subtract | Self::Add | Self::Multiply => &[(Result, Float)],
            Self::Compare => &[(Result, Boolean)],
            Self::SetHealth | Self::Death | Self::Print | Self::Function | Self::Macro => {
                &[(Next, Execution)]
            }
            Self::Branch => &[(True, Execution), (False, Execution)],
            Self::Boolean => &[(Value, Boolean)],
            Self::Delay => &[(Completed, Execution)],
            Self::Reroute => &[(Out, Float)],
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

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Target {
    #[default]
    Character,
    Entity,
    Global,
}

impl Target {
    pub const ALL: [Self; 3] = [Self::Character, Self::Entity, Self::Global];
}

impl std::fmt::Display for Target {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Character => "Self (Character)",
            Self::Entity => "Selected entity",
            Self::Global => "Global",
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Properties {
    pub target: Target,
    pub enabled: bool,
    pub breakpoint: bool,
}

impl Default for Properties {
    fn default() -> Self {
        Self {
            target: Target::default(),
            enabled: true,
            breakpoint: false,
        }
    }
}

/// Owned clipboard data, independent of document identity and links.
/// Constructed only by explicit authoring commands.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NodeTemplate {
    pub(super) kind: Kind,
    pub(super) title: Option<Box<str>>,
    pub(super) position: Position,
    pub(super) properties: Properties,
}

impl NodeTemplate {
    pub(super) fn new(kind: Kind, position: Position) -> Self {
        Self {
            kind,
            title: None,
            position,
            properties: Properties::default(),
        }
    }

    pub const fn position(&self) -> Position {
        self.position
    }
}

#[derive(Debug, Eq, PartialEq)]
pub struct Node {
    pub(super) id: NodeId,
    pub(super) kind: Kind,
    pub(super) title: Option<Box<str>>,
    pub(super) appearance: super::Revision,
    pub(super) position: Position,
    pub(super) properties: Properties,
    pub(super) incoming: [Option<Incoming>; 2],
}

impl Node {
    pub(super) fn from_template(
        id: NodeId,
        template: NodeTemplate,
        position: Position,
        appearance: super::Revision,
    ) -> Self {
        Self {
            id,
            kind: template.kind,
            title: template.title,
            appearance,
            position,
            properties: template.properties,
            incoming: [None; 2],
        }
    }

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

    pub fn template(&self) -> NodeTemplate {
        NodeTemplate {
            kind: self.kind,
            title: self.title.clone(),
            position: self.position,
            properties: self.properties,
        }
    }

    pub const fn properties(&self) -> Properties {
        self.properties
    }

    pub const fn position(&self) -> Position {
        self.position
    }

    pub(super) fn slot(&self, pin: Pin) -> Option<usize> {
        self.kind.inputs().iter().position(|(key, _)| *key == pin)
    }
}
