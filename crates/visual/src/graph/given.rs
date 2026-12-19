//! The values a node gives to its own inputs, used while nothing is connected
//! to them.

use super::{DataType, GraphError, Literal, LiteralError, Pin, PinSpec, SymbolId, ValueType};

/// One value for each input that has one, in ascending order of pin.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Given(Box<[(Pin, Literal)]>);

impl Given {
    /// Whether an input of `ty` can be given a value where it is. An object is
    /// one that exists, so it is always connected.
    pub const fn admits(ty: ValueType) -> bool {
        matches!(ty, ValueType::Data(ty) if !matches!(ty, DataType::Object(_) | DataType::Weak(_)))
    }

    /// Whether the input `spec` takes a value of its own: the object a node
    /// acts on is always connected, or the object itself.
    pub const fn takes(spec: &PinSpec) -> bool {
        Self::admits(spec.ty) && !matches!(spec.pin, Pin::Target)
    }

    /// The values as they are stored, if each is of a different input.
    pub fn new(values: Vec<(Pin, Literal)>) -> Option<Self> {
        let ordered = values.windows(2).all(|pair| match pair {
            [(one, _), (other, _)] => one < other,
            _ => true,
        });
        ordered.then(|| Self(values.into_boxed_slice()))
    }

    pub const fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (Pin, &Literal)> {
        self.0.iter().map(|(pin, value)| (*pin, value))
    }

    pub fn get(&self, pin: Pin) -> Option<&Literal> {
        let at = self.0.binary_search_by_key(&pin, |(held, _)| *held);
        self.0.get(at.ok()?).map(|(_, value)| value)
    }

    pub(super) fn admit(&self) -> Result<(), LiteralError> {
        self.0.iter().try_for_each(|(_, value)| value.admit())
    }

    /// These values with the one of `pin` replaced, or taken away.
    #[must_use]
    pub(crate) fn with(&self, pin: Pin, value: Option<Literal>) -> Self {
        let others = self.0.iter().filter(|(held, _)| *held != pin);
        let others = others.cloned().chain(value.map(|value| (pin, value)));
        let mut values: Vec<_> = others.collect();
        values.sort_unstable_by_key(|(held, _)| *held);
        Self(values.into())
    }

    /// The same values after `change`.
    #[must_use]
    pub(crate) fn changed(&self, change: impl Fn(&Literal) -> Literal) -> Self {
        let values = self.0.iter().map(|(pin, value)| (*pin, change(value)));
        Self(values.collect())
    }

    /// The same values where both ends of an identity are renamed.
    #[must_use]
    pub(crate) fn renamed(self, rename: &impl Fn(SymbolId) -> SymbolId) -> Self {
        let values = self.0.iter().map(|(pin, value)| {
            let pin = match pin {
                Pin::Port(id) => Pin::Port(rename(*id)),
                other => *other,
            };
            (pin, value.renamed(rename))
        });
        let mut values: Vec<_> = values.collect();
        values.sort_unstable_by_key(|(held, _)| *held);
        Self(values.into())
    }

    /// The same values, of which `inputs` says which still mean something.
    #[must_use]
    pub(super) fn kept(&self, inputs: &[PinSpec]) -> Self {
        let values = self.0.iter().filter(|(pin, value)| {
            let spec = inputs.iter().find(|spec| spec.pin == *pin);
            spec.is_some_and(|spec| spec.ty == ValueType::Data(value.data_type()))
        });
        Self(values.cloned().collect())
    }

    /// Whether `value` can be given to the input `spec`.
    pub(super) fn fits(spec: &PinSpec, value: &Literal) -> Result<(), GraphError> {
        let fits = Self::admits(spec.ty) && spec.ty == ValueType::Data(value.data_type());
        if fits && !matches!(value, Literal::Absent(_)) && value.admit().is_ok() {
            Ok(())
        } else {
            Err(GraphError::InvalidLiteral)
        }
    }
}
