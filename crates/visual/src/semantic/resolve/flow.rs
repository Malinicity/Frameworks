//! The contracts of the nodes that decide which way execution goes.

use super::{data, title};
use crate::graph::{Contract, DataType, Flow, Pin, PinSpec, ValueType};
use crate::semantic::Symbols;

fn path(pin: Pin, label: &str) -> PinSpec {
    PinSpec::named(pin, ValueType::Execution, label)
}

fn numbered(stem: &str, at: u8) -> String {
    let mut name = String::from(stem);
    name.push_str(&at.to_string());
    name
}

/// One path out per position.
fn paths(stem: &str, count: u8) -> Vec<PinSpec> {
    let each = (0..count).map(|at| path(Pin::Slot(at), &numbered(stem, at)));
    each.collect()
}

fn named(pin: Pin, ty: DataType, label: &str) -> PinSpec {
    PinSpec::named(pin, ty.value(), label)
}

impl Symbols {
    /// The contract of `flow`, or `None` when no such node exists here.
    pub(super) fn flow_contract(&self, flow: Flow) -> Option<Contract> {
        if !flow.is_valid() {
            return None;
        }
        let enter = path(Pin::Enter, "Exec");
        let after = || path(Pin::Completed, "Completed");
        let body = || path(Pin::Body, "Body");
        let leave = || [path(Pin::Break, "Break"), path(Pin::Continue, "Continue")];
        let reset = || path(Pin::Reset, "Reset");
        let mut name = String::from(flow.title());
        let mut inputs = Vec::from([enter]);
        let outputs = match flow {
            Flow::Sequence(count) => paths("Then ", count),
            Flow::For => {
                inputs.push(data(Pin::First, DataType::Integer));
                inputs.push(data(Pin::Last, DataType::Integer));
                inputs.push(data(Pin::Step, DataType::Integer));
                inputs.extend(leave());
                Vec::from([body(), data(Pin::Index, DataType::Integer), after()])
            }
            Flow::While => {
                inputs.push(data(Pin::Condition, DataType::Boolean));
                inputs.extend(leave());
                Vec::from([body(), after()])
            }
            Flow::Each(ty) => {
                if !self.declares_type(ty) {
                    return None;
                }
                name = title("For Each · ", &self.type_name(ty));
                inputs.push(named(Pin::In, ty, "Items"));
                inputs.extend(leave());
                let held = match ty {
                    DataType::Map(by, of) => [data(Pin::Key, by.ty()), data(Pin::Value, of.ty())],
                    DataType::List(of) => [
                        data(Pin::Item, of.ty()),
                        data(Pin::Index, DataType::Integer),
                    ],
                    DataType::Set(by) => [
                        data(Pin::Item, by.ty()),
                        data(Pin::Index, DataType::Integer),
                    ],
                    _ => return None,
                };
                let mut outputs = Vec::from([body()]);
                outputs.extend(held);
                outputs.push(after());
                outputs
            }
            Flow::Match(ty, count) => {
                name = title("Switch on ", &self.type_name(ty));
                inputs.push(data(Pin::Value, ty));
                let cases = (0..count).map(|at| named(Pin::Slot(at), ty, &numbered("Case ", at)));
                inputs.extend(cases);
                let mut outputs = paths("Case ", count);
                outputs.push(path(Pin::Fallback, "Default"));
                outputs
            }
            Flow::Assert => {
                inputs.push(data(Pin::Condition, DataType::Boolean));
                inputs.push(data(Pin::Message, DataType::Text));
                Vec::from([path(Pin::Next, "Exec")])
            }
            Flow::Fail => {
                inputs.push(data(Pin::Message, DataType::Text));
                Vec::new()
            }
            Flow::Gate(_) => {
                inputs.push(path(Pin::Open, "Open"));
                inputs.push(path(Pin::Close, "Close"));
                inputs.push(path(Pin::Toggle, "Toggle"));
                inputs.push(reset());
                Vec::from([path(Pin::Next, "Exit")])
            }
            Flow::Once(_) => {
                inputs.push(reset());
                Vec::from([path(Pin::Next, "Exit")])
            }
            Flow::Times => {
                inputs.push(named(Pin::Amount, DataType::Integer, "N"));
                inputs.push(reset());
                Vec::from([
                    path(Pin::Next, "Exit"),
                    named(Pin::Index, DataType::Integer, "Count"),
                ])
            }
            Flow::Flip => {
                inputs.push(reset());
                Vec::from([
                    path(Pin::True, "A"),
                    path(Pin::False, "B"),
                    named(Pin::Result, DataType::Boolean, "Is A"),
                ])
            }
            Flow::Multi(count) => {
                inputs.push(reset());
                inputs.push(data(Pin::Loop, DataType::Boolean));
                inputs.push(data(Pin::Random, DataType::Boolean));
                inputs.push(data(Pin::Start, DataType::Integer));
                inputs.push(data(Pin::Seed, DataType::Integer));
                paths("Out ", count)
            }
            Flow::Retrigger => {
                inputs.push(data(Pin::Seconds, DataType::Float));
                Vec::from([after()])
            }
        };
        Some(Contract::resolved(&name, inputs, outputs))
    }
}
