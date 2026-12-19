//! The ports of collection operations.
//!
//! Every operation is pure. One that can miss — an index out of range, an
//! absent key — says so on a `Found` output instead of failing or inventing
//! a value; a future compiler lowers that pair to `Option`.

use super::{data, title};
use crate::graph::{Builtin, Contract, DataType, Element, Operation, Pin, PinSpec};
use crate::semantic::Symbols;

const SEPARATOR: &str = "Separator";

fn text(pin: Pin, label: &str) -> PinSpec {
    PinSpec::named(pin, DataType::Text.value(), label)
}

/// What an operation on one text takes beyond it, and what it gives.
fn textual(operation: Operation) -> Option<(Vec<PinSpec>, Vec<PinSpec>)> {
    let whole = |pin, label| PinSpec::named(pin, DataType::Integer.value(), label);
    let gives = |ty| Vec::from([data(Pin::Result, ty)]);
    let found = data(Pin::Found, DataType::Boolean);
    let same = gives(DataType::Text);
    let (takes, gives) = match operation {
        Operation::Length => (Vec::new(), gives(DataType::Integer)),
        Operation::Contains | Operation::StartsWith | Operation::EndsWith => (
            Vec::from([text(Pin::Item, "Text")]),
            gives(DataType::Boolean),
        ),
        Operation::Find => (
            Vec::from([text(Pin::Item, "Text")]),
            Vec::from([data(Pin::Index, DataType::Integer), found]),
        ),
        Operation::Slice => (
            Vec::from([whole(Pin::First, "First"), whole(Pin::Last, "Last")]),
            same,
        ),
        Operation::Split => (
            Vec::from([text(Pin::Key, SEPARATOR)]),
            gives(DataType::List(Element::Text)),
        ),
        Operation::Substitute => (
            Vec::from([text(Pin::Left, "From"), text(Pin::Right, "To")]),
            same,
        ),
        Operation::PadStart | Operation::PadEnd => (
            Vec::from([whole(Pin::Index, "Length"), text(Pin::Item, "Fill")]),
            same,
        ),
        Operation::Fill => {
            let items = DataType::List(Element::Text);
            (Vec::from([data(Pin::Item, items)]), same)
        }
        Operation::Reverse | Operation::Upper | Operation::Lower | Operation::Trim => {
            (Vec::new(), same)
        }
        Operation::ToInteger => {
            let number = data(Pin::Result, DataType::Integer);
            (Vec::new(), Vec::from([number, found]))
        }
        Operation::ToFloat => {
            let number = data(Pin::Result, DataType::Float);
            (Vec::new(), Vec::from([number, found]))
        }
        Operation::ToName => (Vec::new(), gives(DataType::Builtin(Builtin::StringName))),
        Operation::ToPath => (Vec::new(), gives(DataType::Builtin(Builtin::NodePath))),
        _ => return None,
    };
    Some((takes, gives))
}

impl Symbols {
    /// The contract of an operation on a text or of the text of a value.
    fn text_contract(&self, operation: Operation, ty: DataType) -> Option<Contract> {
        if operation == Operation::Show {
            let name = title(&self.type_name(ty), " to Text");
            let gives = Vec::from([data(Pin::Result, DataType::Text)]);
            return Some(Contract::resolved(
                &name,
                Vec::from([data(Pin::Value, ty)]),
                gives,
            ));
        }
        if ty != DataType::Text {
            return None;
        }
        let name = title(operation.label(), " (Text)");
        if operation == Operation::Concatenate {
            let inputs = Vec::from([data(Pin::Left, ty), data(Pin::Right, ty)]);
            let gives = Vec::from([data(Pin::Result, ty)]);
            return Some(Contract::resolved(&name, inputs, gives));
        }
        let (takes, gives) = textual(operation)?;
        let mut inputs = Vec::from([data(Pin::Value, ty)]);
        inputs.extend(takes);
        Some(Contract::resolved(&name, inputs, gives))
    }

    pub(super) fn collection_contract(
        &self,
        operation: Operation,
        ty: DataType,
    ) -> Option<Contract> {
        if let Some(contract) = self.text_contract(operation, ty) {
            return Some(contract);
        }
        let value = data(Pin::Value, ty);
        let result = data(Pin::Result, ty);
        let found = data(Pin::Found, DataType::Boolean);
        let index = data(Pin::Index, DataType::Integer);
        let first = data(Pin::First, DataType::Integer);
        let last = data(Pin::Last, DataType::Integer);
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
            Operation::Items | Operation::Keys | Operation::Values => {
                let listed = match (operation, ty) {
                    (Operation::Items, DataType::Set(of)) => of.ty(),
                    (Operation::Keys, DataType::Map(by, _)) => by.ty(),
                    (Operation::Values, DataType::Map(_, of)) => of.ty(),
                    _ => return None,
                };
                let listed = DataType::List(Element::of(listed)?);
                (Vec::from([value]), Vec::from([data(Pin::Result, listed)]))
            }
            Operation::First | Operation::Last => (Vec::from([value]), Vec::from([held, found])),
            Operation::Find => (Vec::from([value, held]), Vec::from([index, found])),
            Operation::Reverse | Operation::Sort => (Vec::from([value]), Vec::from([result])),
            Operation::Slice => (Vec::from([value, first, last]), Vec::from([result])),
            Operation::Shuffle => (
                Vec::from([value, data(Pin::Seed, DataType::Integer)]),
                Vec::from([result]),
            ),
            Operation::Join => {
                let between = PinSpec::named(Pin::Key, DataType::Text.value(), SEPARATOR);
                (
                    Vec::from([value, between]),
                    Vec::from([data(Pin::Result, DataType::Text)]),
                )
            }
            Operation::Union
            | Operation::Intersection
            | Operation::Difference
            | Operation::Concatenate => (
                Vec::from([data(Pin::Left, ty), data(Pin::Right, ty)]),
                Vec::from([result]),
            ),
            _ => return None,
        };
        let mut name = title(operation.label(), " (");
        name.push_str(&self.type_name(ty));
        name.push(')');
        Some(Contract::resolved(&name, inputs, outputs))
    }
}
