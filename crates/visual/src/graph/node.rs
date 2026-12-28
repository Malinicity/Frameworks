use super::slots::{self, Side, Slots};
use super::{Contract, Given, Kind, Literal, Pin, PinSpec, Trigger, ValueType};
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

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
/// What the nodes of older documents were said to act on. It is kept, and has
/// no effect: a node says it by its own input.
pub enum Target {
    #[default]
    Character,
    Entity,
    Global,
}

/// The pin of execution among `pins`, when there is exactly one.
fn only(pins: &[PinSpec]) -> Option<Pin> {
    let mut ways = pins.iter().filter(|spec| spec.ty == ValueType::Execution);
    let way = ways.next()?;
    ways.next().is_none().then_some(way.pin)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Properties {
    pub target: Target,
    pub enabled: bool,
    pub breakpoint: bool,
    /// Whether only a Debug build runs it; a Release build passes over it.
    pub development: bool,
}

impl Default for Properties {
    fn default() -> Self {
        Self {
            target: Target::default(),
            enabled: true,
            breakpoint: false,
            development: false,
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
    pub(super) trigger: Option<Box<Trigger>>,
    pub(super) literal: Option<Literal>,
    pub(super) given: Given,
    pub(super) resolved: Option<Arc<Contract>>,
}

impl NodeTemplate {
    pub(crate) fn new(kind: Kind, position: Position) -> Self {
        Self {
            kind,
            title: None,
            position,
            properties: Properties::default(),
            trigger: None,
            literal: match kind {
                Kind::Literal(ty) => Some(Literal::default_of(ty)),
                _ => None,
            },
            given: Given::default(),
            resolved: None,
        }
    }

    /// A node that refers to a declaration, with the contract resolved from it.
    /// This node, with `value` written in the input `pin`.
    pub(crate) fn giving(mut self, pin: Pin, value: Literal) -> Self {
        self.given = self.given.with(pin, Some(value));
        self
    }

    pub(crate) fn resolved(kind: Kind, position: Position, contract: Arc<Contract>) -> Self {
        Self {
            resolved: Some(contract),
            ..Self::new(kind, position)
        }
    }

    /// What `old` says besides its meaning, on the node that replaces it.
    pub(crate) fn keep(&mut self, old: &Node) {
        self.properties = old.properties();
        self.trigger.clone_from(&old.trigger);
        self.title.clone_from(&old.title);
        self.given = old.given.clone();
    }

    /// The stored data of a node, to be placed again at `position` as `kind`.
    pub(crate) fn recorded(record: &super::NodeRecord, kind: Kind, position: Position) -> Self {
        Self {
            kind,
            title: record.title.clone(),
            position,
            properties: record.properties,
            trigger: record
                .trigger
                .as_deref()
                .and_then(|held| held.clone().portable().boxed()),
            literal: record.literal.clone(),
            given: record.given.clone(),
            resolved: None,
        }
    }

    /// The same node data with `literal` for its value.
    pub(crate) fn holding(self, literal: Literal) -> Self {
        Self {
            literal: Some(literal),
            ..self
        }
    }

    /// The same node data presenting `contract`.
    pub(crate) fn with_contract(self, contract: Arc<Contract>) -> Self {
        Self {
            resolved: Some(contract),
            ..self
        }
    }

    /// The same node data as `kind`, presenting `contract` if it is resolved.
    pub(crate) fn rebound(&self, kind: Kind, contract: Option<Arc<Contract>>) -> Self {
        Self {
            kind,
            resolved: contract,
            ..self.clone()
        }
    }

    /// The same node data with the identities in its values replaced.
    pub(crate) fn revalued(mut self, rename: &impl Fn(super::SymbolId) -> super::SymbolId) -> Self {
        self.literal = self.literal.map(|held| held.renamed(rename));
        self.given = self.given.renamed(rename);
        self.trigger = self.trigger.and_then(|held| held.renamed(rename).boxed());
        self
    }

    /// The same node data without what of its breakpoint names other nodes.
    pub(super) fn portable(mut self) -> Self {
        self.trigger = self.trigger.and_then(|held| held.portable().boxed());
        self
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

#[derive(Debug, Eq, PartialEq)]
pub struct Node {
    pub(super) id: NodeId,
    pub(super) kind: Kind,
    pub(super) title: Option<Box<str>>,
    pub(super) appearance: super::Revision,
    pub(super) position: Position,
    pub(super) properties: Properties,
    /// Held apart, as the literal is: few nodes have a breakpoint that does
    /// more than stop.
    pub(super) trigger: Option<Box<Trigger>>,
    /// Held apart: only literal nodes have one, and every node would pay for its size.
    pub(super) literal: Option<Box<Literal>>,
    /// What its own inputs take while nothing is connected to them.
    pub(super) given: Given,
    pub(super) resolved: Option<Arc<Contract>>,
    pub(super) slots: Slots,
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
        let given = match &template.resolved {
            Some(contract) => template.given.kept(contract.inputs()),
            None => template.given.kept(template.kind.contract().inputs()),
        };
        given
            .admit()
            .map_err(|_| super::GraphError::InvalidLiteral)?;
        Ok(Self {
            id,
            kind: template.kind,
            title: template.title,
            appearance,
            position,
            properties: template.properties,
            trigger: template.trigger,
            literal: template.literal.map(Box::new),
            given,
            resolved: template.resolved,
            slots: Slots::reserved(slots::widest(template.kind))?,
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

    /// The output that feeds the data input `input`, if one does. Execution
    /// inputs may have several predecessors: see [`super::Graph::sources`].
    pub fn incoming_from(&self, input: Pin) -> Option<Endpoint> {
        self.slots.get(Side::Input, input).map(|held| held.far)
    }

    /// Whether execution can pass over it when it is turned off: it comes in
    /// and goes out by one way only.
    pub fn is_passable(&self) -> bool {
        self.way_in().is_some() && self.way_out().is_some()
    }

    /// Whether execution comes in or goes out of it at all.
    pub fn is_step(&self) -> bool {
        let mut pins = self.inputs().iter().chain(self.outputs());
        pins.any(|spec| spec.ty == ValueType::Execution)
    }

    /// The one way execution comes in by.
    fn way_in(&self) -> Option<Pin> {
        only(self.inputs())
    }

    /// The one way execution goes on by.
    pub fn way_out(&self) -> Option<Pin> {
        only(self.outputs())
    }

    /// The constant of a literal node.
    pub fn literal(&self) -> Option<&Literal> {
        self.literal.as_deref()
    }

    /// What the input `pin` takes while nothing is connected to it, if the
    /// node itself says it. One of another type than the input has now says
    /// nothing.
    pub fn given(&self, pin: Pin) -> Option<&Literal> {
        let held = self.given.get(pin)?;
        let ty = self.input_type(pin)?;
        (ty == ValueType::Data(held.data_type())).then_some(held)
    }

    /// The values written in the node: its constant, and those of its inputs.
    pub fn values(&self) -> impl Iterator<Item = &Literal> {
        let given = self.given.iter().map(|(_, value)| value);
        self.literal().into_iter().chain(given)
    }

    /// What is worth keeping of the values of its inputs. Nothing is let go
    /// while the declaration that says the inputs is missing.
    pub(super) fn kept(&self) -> Given {
        if self.is_missing() || matches!(self.kind, Kind::Unknown(_)) {
            self.given.clone()
        } else {
            self.given.kept(self.inputs())
        }
    }

    /// The values written in its inputs, whether or not each still means something.
    pub(crate) const fn given_values(&self) -> &Given {
        &self.given
    }

    /// The values of its inputs after `conform`, and how many that changes.
    pub(crate) fn conformed(&self, conform: impl Fn(&Literal) -> Literal) -> (Given, usize) {
        let after = self.given.changed(conform);
        let pairs = self.given.iter().zip(after.iter());
        let changed = pairs.filter(|(old, new)| old != new).count();
        (after, changed)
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
            trigger: self.trigger.clone(),
            literal: self.literal().cloned(),
            given: self.kept(),
            resolved: self.resolved.clone(),
        }
    }

    pub const fn properties(&self) -> Properties {
        self.properties
    }

    /// What its breakpoint does, when `properties().breakpoint` says it has
    /// one.
    pub fn trigger(&self) -> &Trigger {
        match &self.trigger {
            Some(held) => held,
            None => &super::trigger::PLAIN,
        }
    }

    pub const fn position(&self) -> Position {
        self.position
    }
}
