use super::incoming::Incomings;
use super::{Contract, Kind, Literal, Pin, PinSpec, ValueType};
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
    pub(crate) fn new(kind: Kind, position: Position) -> Self {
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

    /// The stored data of a node, to be placed again at `position` as `kind`.
    pub(crate) fn recorded(record: &super::NodeRecord, kind: Kind, position: Position) -> Self {
        Self {
            kind,
            title: record.title.clone(),
            position,
            properties: record.properties,
            literal: record.literal.clone(),
            resolved: None,
        }
    }

    /// The same node data presenting `contract`.
    pub(crate) fn with_contract(self, contract: Arc<Contract>) -> Self {
        Self {
            resolved: Some(contract),
            ..self
        }
    }

    /// The ports the node will present.
    pub(crate) fn contract(&self) -> &Contract {
        match &self.resolved {
            Some(contract) => contract,
            None => self.kind.contract(),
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
        Kind::Call(_)
        | Kind::Return(_)
        | Kind::Make(_)
        | Kind::Emit(_)
        | Kind::Expand(_)
        | Kind::Outputs(_) => super::MAX_PORTS + 1,
        Kind::Collection(..) => 3,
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
