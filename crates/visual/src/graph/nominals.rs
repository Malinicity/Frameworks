//! What a graph knows about the nominal types of its document, and the one
//! rule that decides which connections its types admit.
//!
//! It is derived from the declarations and replaced whenever they change. A
//! graph that was given none can prove nothing about a nominal type, so it
//! admits no new connection that carries one.

use super::{DataType, GraphError, SymbolId, ValueType};

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct Nominals {
    /// Whether a weak reference is kept apart from the object it names, as
    /// documents of a schema before 22 had it.
    apart: bool,
    /// Structures, enumerations, classes and imports, ascending.
    declared: Vec<SymbolId>,
    /// Each class or import with the nearest class or import it inherits from,
    /// ascending.
    bases: Vec<(SymbolId, SymbolId)>,
    /// Each class with an interface it has.
    interfaces: Vec<(SymbolId, SymbolId)>,
}

impl Nominals {
    pub(crate) fn new(mut declared: Vec<SymbolId>, mut bases: Vec<(SymbolId, SymbolId)>) -> Self {
        declared.sort_unstable();
        bases.sort_unstable();
        let interfaces = Vec::new();
        Self {
            apart: false,
            declared,
            bases,
            interfaces,
        }
    }

    /// The same rules without the one between weak references and objects.
    pub(crate) fn keeping_weak_apart(&self) -> Self {
        let mut apart = self.clone();
        apart.apart = true;
        apart
    }

    /// Whether a connection holds a reference weakly at one end at least, of a
    /// class that is or inherits from the class at the other.
    fn refers(&self, output: DataType, input: DataType) -> bool {
        match (output, input) {
            (DataType::Weak(class), DataType::Object(base))
            | (DataType::Object(class) | DataType::Weak(class), DataType::Weak(base)) => {
                !self.apart && self.is_a(class, base)
            }
            _ => false,
        }
    }

    pub(crate) fn with(mut self, interfaces: Vec<(SymbolId, SymbolId)>) -> Self {
        self.interfaces = interfaces;
        self
    }

    fn base(&self, class: SymbolId) -> Option<SymbolId> {
        let found = self.bases.binary_search_by_key(&class, |(id, _)| *id);
        let (_, base) = self.bases.get(found.ok()?)?;
        Some(*base)
    }

    /// Whether `class` is `ancestor` or inherits from it.
    fn is_a(&self, class: SymbolId, ancestor: SymbolId) -> bool {
        let mut current = Some(class);
        for _ in 0..=self.bases.len() {
            match current {
                Some(found) if found == ancestor => return true,
                Some(found) if self.interfaces.contains(&(found, ancestor)) => return true,
                Some(found) => current = self.base(found),
                None => return false,
            }
        }
        false
    }

    fn declares(&self, ty: ValueType) -> bool {
        let ValueType::Data(data) = ty else {
            return true;
        };
        let mut named = data.nominals();
        named.all(|id| self.declared.binary_search(&id).is_ok())
    }

    /// The type a connection from `output` to `input` carries. Types match
    /// exactly, except that a reference to a class satisfies a reference to
    /// one of its bases, held weakly or not at either end; collections are
    /// invariant and conversions are nodes.
    /// A data pin of unknown type gives no evidence against another data pin.
    pub(crate) fn carried(
        &self,
        output: ValueType,
        input: ValueType,
    ) -> Result<ValueType, GraphError> {
        let execution = output == ValueType::Execution || input == ValueType::Execution;
        match (output, input) {
            (ValueType::Unknown, _) | (_, ValueType::Unknown) if !execution => {
                Ok(ValueType::Unknown)
            }
            _ if output == input => Ok(output),
            (ValueType::Data(DataType::Object(class)), ValueType::Data(DataType::Object(base)))
                if self.is_a(class, base) =>
            {
                Ok(output)
            }
            (ValueType::Data(DataType::Stored(class)), ValueType::Data(DataType::Stored(base)))
                if self.is_a(class, base) =>
            {
                Ok(output)
            }
            (ValueType::Data(from), ValueType::Data(to)) if self.refers(from, to) => Ok(output),
            (ValueType::INTEGER, ValueType::FLOAT) | (ValueType::FLOAT, ValueType::INTEGER) => {
                Err(GraphError::NeedsConversion)
            }
            _ => Err(GraphError::IncompatibleType),
        }
    }

    /// As [`Nominals::carried`], for a connection that is being made: every
    /// declaration its types name must also exist.
    pub(crate) fn offered(
        &self,
        output: ValueType,
        input: ValueType,
    ) -> Result<ValueType, GraphError> {
        let ty = self.carried(output, input)?;
        if self.declares(output) && self.declares(input) {
            Ok(ty)
        } else {
            Err(GraphError::Unresolved)
        }
    }
}
