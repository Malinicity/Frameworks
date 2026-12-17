//! Pins and the contract a node presents: its title and typed ports.
//!
//! Catalog nodes share a static contract. Nodes that refer to a declaration
//! hold one resolved from that declaration; it is derived data and is never
//! persisted. Ports are identified by [`Pin`], never by position or name.

use super::{DataType, Kind, ValueType};
use std::borrow::Cow;
use std::sync::Arc;

/// Persistent identity of a declaration or of one of its ports.
/// Parameters, and separately results, of one function.
pub const MAX_PORTS: usize = 32;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct SymbolId(u32);

impl SymbolId {
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    pub const fn number(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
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
    Index,
    Key,
    Found,
    Item,
    /// The object whose member a node uses.
    Target,
    /// A parameter or result of a declared function.
    Port(SymbolId),
}

impl Pin {
    /// Display name of a catalog pin. A port is named by its contract.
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
            Self::Index => "Index",
            Self::Key => "Key",
            Self::Found => "Found",
            Self::Item => "Item",
            Self::Target => "Target",
            Self::Port(_) => "Port",
        }
    }
}

#[derive(Clone, Debug)]
enum Label {
    Static(&'static str),
    Shared(Arc<str>),
}

impl Label {
    fn as_str(&self) -> &str {
        match self {
            Self::Static(text) => text,
            Self::Shared(text) => text,
        }
    }
}

impl PartialEq for Label {
    fn eq(&self, other: &Self) -> bool {
        self.as_str() == other.as_str()
    }
}

impl Eq for Label {}

/// One input or output of a node.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PinSpec {
    pub pin: Pin,
    pub ty: ValueType,
    label: Label,
}

impl PinSpec {
    pub fn named(pin: Pin, ty: ValueType, label: &str) -> Self {
        Self {
            pin,
            ty,
            label: Label::Shared(label.into()),
        }
    }

    pub fn label(&self) -> &str {
        self.label.as_str()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Contract {
    title: Label,
    inputs: Cow<'static, [PinSpec]>,
    outputs: Cow<'static, [PinSpec]>,
    /// The declaration is absent, and the ports are only the ones stored
    /// connections mention.
    missing: bool,
}

impl Contract {
    pub fn resolved(title: &str, inputs: Vec<PinSpec>, outputs: Vec<PinSpec>) -> Self {
        Self {
            title: Label::Shared(title.into()),
            inputs: Cow::Owned(inputs),
            outputs: Cow::Owned(outputs),
            missing: false,
        }
    }

    pub(super) fn missing(title: &str, inputs: Vec<PinSpec>, outputs: Vec<PinSpec>) -> Self {
        Self {
            missing: true,
            ..Self::resolved(title, inputs, outputs)
        }
    }

    pub(super) const fn is_missing(&self) -> bool {
        self.missing
    }

    pub fn title(&self) -> &str {
        self.title.as_str()
    }

    pub fn inputs(&self) -> &[PinSpec] {
        &self.inputs
    }

    pub fn outputs(&self) -> &[PinSpec] {
        &self.outputs
    }

    pub fn input(&self, pin: Pin) -> Option<&PinSpec> {
        self.inputs.iter().find(|spec| spec.pin == pin)
    }

    pub fn output(&self, pin: Pin) -> Option<&PinSpec> {
        self.outputs.iter().find(|spec| spec.pin == pin)
    }
}

const fn spec(pin: Pin, ty: ValueType) -> PinSpec {
    PinSpec {
        pin,
        ty,
        label: Label::Static(pin.label()),
    }
}

macro_rules! contract {
    ($title:literal, [$($input:ident: $input_ty:ident),*], [$($output:ident: $output_ty:ident),*]) => {{
        const CONTRACT: &Contract = &Contract {
            title: Label::Static($title),
            inputs: Cow::Borrowed(&[$(spec(Pin::$input, ValueType::$input_ty)),*]),
            outputs: Cow::Borrowed(&[$(spec(Pin::$output, ValueType::$output_ty)),*]),
            missing: false,
        };
        CONTRACT
    }};
}

impl Kind {
    /// The contract every node of this kind shares. Kinds that refer to a
    /// declaration have no ports until they are resolved against it.
    pub const fn contract(self) -> &'static Contract {
        match self {
            Self::Damage => contract!("On Damage Received", [], [Next: Execution, Amount: FLOAT]),
            Self::Health => contract!("Get Health", [], [Value: FLOAT]),
            Self::Subtract => {
                contract!("Subtract (Pure)", [Left: FLOAT, Right: FLOAT], [Result: FLOAT])
            }
            Self::SetHealth => {
                contract!("Set Health", [Enter: Execution, Value: FLOAT], [Next: Execution])
            }
            Self::Compare => {
                contract!("Health ≤ 0", [Left: FLOAT, Right: FLOAT], [Result: BOOLEAN])
            }
            Self::Branch => {
                contract!("Branch", [Enter: Execution, Condition: BOOLEAN], [True: Execution, False: Execution])
            }
            Self::Death => contract!("Handle Death", [Enter: Execution], [Next: Execution]),
            Self::Print => contract!("Print", [Enter: Execution, Message: TEXT], [Next: Execution]),
            Self::Constant => contract!("Float Constant", [], [Value: FLOAT]),
            Self::Add => contract!("Add (Pure)", [Left: FLOAT, Right: FLOAT], [Result: FLOAT]),
            Self::Multiply => {
                contract!("Multiply (Pure)", [Left: FLOAT, Right: FLOAT], [Result: FLOAT])
            }
            Self::Boolean => contract!("Boolean", [], [Value: BOOLEAN]),
            Self::Delay => {
                contract!("Await Timer", [Enter: Execution, Seconds: FLOAT], [Completed: Execution])
            }
            Self::Reroute => contract!("Reroute", [In: FLOAT], [Out: FLOAT]),
            Self::Relay(None) => contract!("Reroute", [Enter: Execution], [Next: Execution]),
            Self::Relay(Some(DataType::Float)) => contract!("Reroute", [In: FLOAT], [Out: FLOAT]),
            Self::Relay(Some(DataType::Integer)) => {
                contract!("Reroute", [In: INTEGER], [Out: INTEGER])
            }
            Self::Relay(Some(DataType::Boolean)) => {
                contract!("Reroute", [In: BOOLEAN], [Out: BOOLEAN])
            }
            Self::Relay(Some(DataType::Text)) => contract!("Reroute", [In: TEXT], [Out: TEXT]),
            Self::Relay(Some(_)) => contract!("Reroute", [], []),
            Self::Function => contract!("Function", [Enter: Execution], [Next: Execution]),
            Self::Macro => contract!("Macro", [Enter: Execution], [Next: Execution]),
            Self::Literal(DataType::Float) => contract!("f32 Literal", [], [Value: FLOAT]),
            Self::Literal(DataType::Integer) => contract!("i64 Literal", [], [Value: INTEGER]),
            Self::Literal(DataType::Boolean) => contract!("bool Literal", [], [Value: BOOLEAN]),
            Self::Literal(DataType::Text) => contract!("String Literal", [], [Value: TEXT]),
            Self::AddInteger => {
                contract!("Add i64 (Pure)", [Left: INTEGER, Right: INTEGER], [Result: INTEGER])
            }
            Self::SubtractInteger => {
                contract!("Subtract i64 (Pure)", [Left: INTEGER, Right: INTEGER], [Result: INTEGER])
            }
            Self::MultiplyInteger => {
                contract!("Multiply i64 (Pure)", [Left: INTEGER, Right: INTEGER], [Result: INTEGER])
            }
            Self::ToFloat => contract!("To f32 (Pure)", [Value: INTEGER], [Result: FLOAT]),
            Self::Merge => {
                contract!("Merge", [Left: Execution, Right: Execution], [Next: Execution])
            }
            Self::Literal(_) => contract!("Literal", [], []),
            Self::Get(_) => contract!("Get variable", [], []),
            Self::Set(_) => contract!("Set variable", [], []),
            Self::Call(_) => contract!("Call function", [], []),
            Self::Entry(_) => contract!("Function entry", [], []),
            Self::Return(_) => contract!("Return", [], []),
            Self::Make(_) => contract!("Make structure", [], []),
            Self::Break(_) => contract!("Break structure", [], []),
            Self::Field(_) => contract!("Get field", [], []),
            Self::With(_) => contract!("Set field", [], []),
            Self::Switch(_) => contract!("Switch", [], []),
            Self::Equal(_) => contract!("Equal", [], []),
            Self::Collection(..) => contract!("Collection", [], []),
            Self::Emit(_) => contract!("Emit signal", [], []),
            Self::Handler(_) => contract!("On signal", [], []),
            Self::Expand(_) => contract!("Macro", [], []),
            Self::Inputs(_) => contract!("Inputs", [], []),
            Self::Outputs(_) => contract!("Outputs", [], []),
        }
    }
}
