//! The contracts of the nodes that work on one value type.

use super::{data, title};
use crate::graph::{Contract, DataType, Form, Kind, Operator, Pin, PinSpec};
use crate::semantic::Symbols;

impl Symbols {
    /// The contract of a node over a value type, or `None` if the type does
    /// not have it.
    pub(super) fn value_contract(&self, kind: Kind) -> Option<Contract> {
        let boolean = || Vec::from([data(Pin::Result, DataType::Boolean)]);
        Some(match kind {
            Kind::Flow(flow) => return self.flow_contract(flow),
            Kind::Refer(refer) => return self.refer_contract(refer),
            Kind::Service(service, of) => return self.service_contract(service, of),
            Kind::Compose(of) | Kind::Decompose(of) => {
                let ty = match of.form() {
                    Form::Reals(_) => DataType::Float,
                    Form::Wholes(_) => DataType::Integer,
                    Form::Text | Form::Handle => return None,
                };
                let names = (0..).zip(of.components());
                let parts = names
                    .map(|(at, name)| PinSpec::named(Pin::Slot(at), ty.value(), name))
                    .collect();
                let whole = Vec::from([data(Pin::Value, DataType::Builtin(of))]);
                if matches!(kind, Kind::Compose(_)) {
                    Contract::resolved(&title("Make ", of.label()), parts, whole)
                } else {
                    Contract::resolved(&title("Break ", of.label()), whole, parts)
                }
            }
            Kind::Operate(operator, of) if operator.admits(of) => {
                let ty = DataType::Builtin(of);
                let mut inputs = Vec::from([data(Pin::Left, ty)]);
                let mut name = String::new();
                if operator != Operator::Negate {
                    name.push_str(of.label());
                    name.push(' ');
                }
                name.push_str(operator.sign());
                name.push(' ');
                match operator.operand(of) {
                    Some(operand) => {
                        inputs.push(data(Pin::Right, operand));
                        name.push_str(&self.type_name(operand));
                    }
                    None => name.push_str(of.label()),
                }
                let result = DataType::Builtin(operator.result(of));
                Contract::resolved(&name, inputs, Vec::from([data(Pin::Result, result)]))
            }
            Kind::Same(ty) if self.declares_type(ty) => {
                let name = title("A = B · ", &self.type_name(ty));
                let inputs = Vec::from([data(Pin::Left, ty), data(Pin::Right, ty)]);
                Contract::resolved(&name, inputs, boolean())
            }
            Kind::Select(ty) if !ty.is_primitive() && self.declares_type(ty) => {
                let name = title("Select ", &self.type_name(ty));
                let condition = data(Pin::Condition, DataType::Boolean);
                let inputs = Vec::from([condition, data(Pin::True, ty), data(Pin::False, ty)]);
                Contract::resolved(&name, inputs, Vec::from([data(Pin::Result, ty)]))
            }
            _ => return None,
        })
    }
}
