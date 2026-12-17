//! The ports of collection operations.
//!
//! Every operation is pure. One that can miss — an index out of range, an
//! absent key — says so on a `Found` output instead of failing or inventing
//! a value; a future compiler lowers that pair to `Option`.

use super::{data, title};
use crate::graph::{Contract, DataType, Operation, Pin};
use crate::semantic::Symbols;

impl Symbols {
    pub(super) fn collection_contract(
        &self,
        operation: Operation,
        ty: DataType,
    ) -> Option<Contract> {
        let value = data(Pin::Value, ty);
        let result = data(Pin::Result, ty);
        let found = data(Pin::Found, DataType::Boolean);
        let index = data(Pin::Index, DataType::Integer);
        // What addresses an entry, and what an entry holds.
        let (address, held) = match ty {
            DataType::List(of) => (index.clone(), data(Pin::Item, of.ty())),
            DataType::Set(of) => (data(Pin::Item, of.ty()), data(Pin::Item, of.ty())),
            DataType::Map(by, of) => (data(Pin::Key, by.ty()), data(Pin::Item, of.ty())),
            _ => return None,
        };
        let is_list = matches!(ty, DataType::List(_));
        let is_map = matches!(ty, DataType::Map(..));
        let (inputs, outputs) = match operation {
            Operation::Length => (
                Vec::from([value]),
                Vec::from([data(Pin::Result, DataType::Integer)]),
            ),
            Operation::Get => (Vec::from([value, address]), Vec::from([held, found])),
            Operation::Replace => (Vec::from([value, index, held]), Vec::from([result, found])),
            Operation::Insert if is_map => (Vec::from([value, address, held]), Vec::from([result])),
            Operation::Insert | Operation::Append => {
                (Vec::from([value, held]), Vec::from([result]))
            }
            Operation::Remove => (Vec::from([value, address]), Vec::from([result, found])),
            Operation::Contains => {
                let probe = if is_list { held } else { address };
                (
                    Vec::from([value, probe]),
                    Vec::from([data(Pin::Result, DataType::Boolean)]),
                )
            }
            Operation::Union | Operation::Intersection | Operation::Difference => (
                Vec::from([data(Pin::Left, ty), data(Pin::Right, ty)]),
                Vec::from([result]),
            ),
        };
        let mut name = title(operation.label(), " (");
        name.push_str(&self.type_name(ty));
        name.push(')');
        Some(Contract::resolved(&name, inputs, outputs))
    }
}
