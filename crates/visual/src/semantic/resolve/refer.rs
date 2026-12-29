//! The contracts of the nodes that work on a reference itself.

use super::{data, execution, title};
use crate::graph::{Contract, DataType, Pin, PinSpec, Refer, SymbolId, ValueType};
use crate::semantic::Symbols;

const FAILED: &str = "Failed";

impl Symbols {
    /// Whether an object held as `of` can turn out to be of `class`, as far as
    /// the document knows both.
    fn narrows(&self, of: SymbolId, class: SymbolId) -> bool {
        self.is_class(of)
            && self.is_class(class)
            && (self.inherits(class, of) || self.inherits(of, class) || self.may_meet(of, class))
    }

    /// Neither inherits from the other, but where one is an interface an object
    /// of a class that inherits from one side may also be of the other.
    fn may_meet(&self, of: SymbolId, class: SymbolId) -> bool {
        (self.is_interface(of) || self.is_interface(class))
            && (self.suits(of, class) || self.suits(class, of))
    }

    pub(super) fn refer_contract(&self, refer: Refer) -> Option<Contract> {
        let name = |class: SymbolId| self.class_name(class);
        let held = |class: SymbolId| data(Pin::Value, DataType::Object(class));
        let known = || Vec::from([data(Pin::Result, DataType::Boolean)]);
        Some(match refer {
            Refer::Itself(class) => {
                let itself = Vec::from([held(class)]);
                Contract::resolved(&title("This ", name(class)?), Vec::new(), itself)
            }
            Refer::Valid(class) => {
                let name = title("Is valid · ", name(class)?);
                Contract::resolved(&name, Vec::from([held(class)]), known())
            }
            Refer::Is(of, class) if self.narrows(of, class) => {
                let name = title("Is a ", name(class)?);
                Contract::resolved(&name, Vec::from([held(of)]), known())
            }
            Refer::Cast(of, class) if self.narrows(of, class) => {
                let ty = DataType::Object(class);
                let outputs = Vec::from([
                    execution(Pin::Next),
                    PinSpec::named(Pin::False, ValueType::Execution, FAILED),
                    PinSpec::named(Pin::Result, ty.value(), name(class)?),
                ]);
                let inputs = Vec::from([execution(Pin::Enter), held(of)]);
                Contract::resolved(&title("Cast to ", name(class)?), inputs, outputs)
            }
            Refer::Is(..) | Refer::Cast(..) => return None,
        })
    }
}
