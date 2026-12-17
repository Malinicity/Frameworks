use super::incoming::Incomings;
use super::{Contract, DataType, Literal, Pin, PinSpec, SymbolId, ValueType};
use std::sync::Arc;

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
pub struct Endpoint {
    pub node: NodeId,
    pub pin: Pin,
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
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
    Literal(DataType),
    AddInteger,
    SubtractInteger,
    MultiplyInteger,
    ToFloat,
    /// Reads the declared variable.
    Get(SymbolId),
    /// Writes the declared variable.
    Set(SymbolId),
    /// Calls the declared function.
    Call(SymbolId),
    /// Where the body of the declared function begins.
    Entry(SymbolId),
    /// Where the body of the declared function hands back its results.
    Return(SymbolId),
}

impl Kind {
    /// The nodes of the sample catalog.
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

    /// Typed literals and operators available in any graph.
    pub const GENERAL: [Self; 8] = [
        Self::Literal(DataType::Integer),
        Self::Literal(DataType::Float),
        Self::Literal(DataType::Boolean),
        Self::Literal(DataType::Text),
        Self::AddInteger,
        Self::SubtractInteger,
        Self::MultiplyInteger,
        Self::ToFloat,
    ];

    /// The declaration this kind refers to, if it refers to one.
    pub const fn symbol(self) -> Option<SymbolId> {
        match self {
            Self::Get(id) | Self::Set(id) | Self::Call(id) | Self::Entry(id) | Self::Return(id) => {
                Some(id)
            }
            _ => None,
        }
    }

    pub fn title(self) -> &'static str {
        // Every kind's shared contract carries a static title.
        self.contract().title()
    }

    pub fn inputs(self) -> &'static [PinSpec] {
        self.contract().inputs()
    }

    pub fn outputs(self) -> &'static [PinSpec] {
        self.contract().outputs()
    }

    pub fn input_type(self, pin: Pin) -> Option<ValueType> {
        self.contract().input(pin).map(|spec| spec.ty)
    }

    pub fn output_type(self, pin: Pin) -> Option<ValueType> {
        self.contract().output(pin).map(|spec| spec.ty)
    }

    pub const fn category(self) -> &'static str {
        match self {
            Self::Damage => "Event",
            Self::Health => "Variable",
            Self::Subtract | Self::Add | Self::Multiply | Self::Constant => "Math",
            Self::AddInteger | Self::SubtractInteger | Self::MultiplyInteger => "Math",
            Self::ToFloat => "Conversion",
            Self::Literal(_) => "Literal",
            Self::SetHealth | Self::Death | Self::Function => "Function",
            Self::Compare | Self::Boolean => "Logic",
            Self::Branch => "Flow",
            Self::Print => "Debug",
            Self::Delay => "Async",
            Self::Reroute => "Layout",
            Self::Macro => "Macro",
            Self::Get(_) | Self::Set(_) => "Variable",
            Self::Call(_) | Self::Entry(_) | Self::Return(_) => "Function",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Damage => "Entry point for the damage-received event.",
            Self::Health => "Reads the current character health as an f32 value.",
            Self::Subtract => "Subtracts B from A. Evaluated on demand through its data output.",
            Self::SetHealth => "Sets the character health and continues execution.",
            Self::Compare => "Compares A with B and returns a Boolean.",
            Self::Branch => "Executes the True or False output according to the Boolean condition.",
            Self::Death => "Invokes the character death handler.",
            Self::Print => "Writes a message and continues execution.",
            Self::Constant => "Provides a typed floating-point literal.",
            Self::Add => "Adds A and B.",
            Self::Multiply => "Multiplies A by B.",
            Self::Boolean => "Provides a Boolean literal.",
            Self::Delay => "Continues execution after the given seconds.",
            Self::Reroute => "Routes a connection without changing its value.",
            Self::Function => "Sample function node. It is not a call to a declared function.",
            Self::Macro => "Sample macro node.",
            Self::Literal(_) => "A constant value of the shown type.",
            Self::AddInteger => "Adds two i64 values.",
            Self::SubtractInteger => "Subtracts B from A, both i64.",
            Self::MultiplyInteger => "Multiplies two i64 values.",
            Self::ToFloat => "Converts an i64 to f32. Large magnitudes lose precision.",
            Self::Get(_) => "Reads a declared variable.",
            Self::Set(_) => "Writes a declared variable and continues execution.",
            Self::Call(_) => "Calls a declared function with the arguments on its inputs.",
            Self::Entry(_) => "Starts the body of the function and provides its parameters.",
            Self::Return(_) => "Ends the function and hands back its results.",
        }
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

/// Owned clipboard data, independent of node identity and links.
/// Constructed only by explicit authoring commands.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NodeTemplate {
    pub(super) kind: Kind,
    pub(super) title: Option<Box<str>>,
    pub(super) position: Position,
    pub(super) properties: Properties,
    pub(super) literal: Option<Literal>,
    pub(super) resolved: Option<Arc<Contract>>,
}

impl NodeTemplate {
    pub(super) fn new(kind: Kind, position: Position) -> Self {
        Self {
            kind,
            title: None,
            position,
            properties: Properties::default(),
            literal: match kind {
                Kind::Literal(ty) => Some(Literal::default_of(ty)),
                _ => None,
            },
            resolved: None,
        }
    }

    /// A node that refers to a declaration, with the contract resolved from it.
    pub(crate) fn resolved(kind: Kind, position: Position, contract: Arc<Contract>) -> Self {
        Self {
            resolved: Some(contract),
            ..Self::new(kind, position)
        }
    }

    /// The same node data presenting `contract`.
    pub(crate) fn with_contract(self, contract: Arc<Contract>) -> Self {
        Self {
            resolved: Some(contract),
            ..self
        }
    }

    pub const fn kind(&self) -> Kind {
        self.kind
    }

    pub const fn position(&self) -> Position {
        self.position
    }
}

/// How many inputs a node of `kind` may ever present, whatever signature its
/// declaration takes later.
pub(super) const fn widest_inputs(kind: Kind) -> usize {
    match kind {
        Kind::Call(_) | Kind::Return(_) => super::MAX_PORTS + 1,
        _ => 2,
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
    pub(super) literal: Option<Literal>,
    pub(super) resolved: Option<Arc<Contract>>,
    pub(super) incoming: Incomings,
}

impl Node {
    pub(super) fn from_template(
        id: NodeId,
        template: NodeTemplate,
        position: Position,
        appearance: super::Revision,
    ) -> Result<Self, super::GraphError> {
        if let Some(literal) = &template.literal {
            literal
                .admit()
                .map_err(|_| super::GraphError::InvalidLiteral)?;
        }
        Ok(Self {
            id,
            kind: template.kind,
            title: template.title,
            appearance,
            position,
            properties: template.properties,
            literal: template.literal,
            resolved: template.resolved,
            incoming: Incomings::reserved(widest_inputs(template.kind))?,
        })
    }

    pub const fn id(&self) -> NodeId {
        self.id
    }

    pub const fn kind(&self) -> Kind {
        self.kind
    }

    pub(super) fn is_missing(&self) -> bool {
        self.resolved.as_deref().is_some_and(Contract::is_missing)
    }

    pub fn contract(&self) -> &Contract {
        match &self.resolved {
            Some(contract) => contract,
            None => self.kind.contract(),
        }
    }

    pub fn inputs(&self) -> &[PinSpec] {
        self.contract().inputs()
    }

    pub fn outputs(&self) -> &[PinSpec] {
        self.contract().outputs()
    }

    pub fn input_type(&self, pin: Pin) -> Option<ValueType> {
        self.contract().input(pin).map(|spec| spec.ty)
    }

    pub fn output_type(&self, pin: Pin) -> Option<ValueType> {
        self.contract().output(pin).map(|spec| spec.ty)
    }

    pub fn title(&self) -> &str {
        match &self.title {
            Some(title) => title,
            None => self.contract().title(),
        }
    }

    /// The output connected to `input`, if one is.
    pub fn incoming_from(&self, input: Pin) -> Option<Endpoint> {
        self.incoming.get(input).map(|link| link.source)
    }

    /// The constant of a literal node.
    pub const fn literal(&self) -> Option<&Literal> {
        self.literal.as_ref()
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
            literal: self.literal.clone(),
            resolved: self.resolved.clone(),
        }
    }

    pub const fn properties(&self) -> Properties {
        self.properties
    }

    pub const fn position(&self) -> Position {
        self.position
    }
}
