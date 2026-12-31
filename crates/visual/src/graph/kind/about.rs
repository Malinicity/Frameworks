//! What each kind is for, as the Palette and the Inspector say it.

use super::{DataType, Kind, Operation, Several};

impl Kind {
    pub const fn category(self) -> &'static str {
        match self {
            Self::Damage | Self::Handler(_) => "Event",
            Self::Health => "Variable",
            Self::Subtract | Self::Add | Self::Multiply | Self::Constant => "Math",
            Self::AddInteger
            | Self::SubtractInteger
            | Self::MultiplyInteger
            | Self::DivideInteger
            | Self::RemainderInteger
            | Self::Divide
            | Self::Remainder
            | Self::DivideOrInteger
            | Self::DivideOr
            | Self::Minimum
            | Self::Maximum
            | Self::Clamp => "Math",
            Self::Truncate | Self::Floor | Self::Ceiling | Self::Round => "Conversion",
            Self::Not | Self::And | Self::Or | Self::Select(_) | Self::Relate(..) => "Logic",
            Self::CancelWaits => "Async",
            Self::ToFloat => "Conversion",
            Self::Literal(_) => "Literal",
            Self::SetHealth | Self::Death | Self::Function => "Function",
            Self::Compare | Self::Boolean => "Logic",
            Self::Branch | Self::Merge => "Flow",
            Self::Flow(flow) => flow.category(),
            Self::Print => "Debug",
            Self::Delay => "Async",
            Self::Reroute | Self::Relay(_) => "Layout",
            Self::Macro | Self::Expand(_) | Self::Inputs(_) | Self::Outputs(_) => "Macro",
            Self::Get(_) | Self::Set(_) => "Variable",
            Self::Call(_) | Self::Parent(_) | Self::Entry(_) | Self::Return(_) => "Function",
            Self::Refer(_) => "Object",
            Self::Service(service, _) => service.category(),
            Self::Make(_) | Self::Break(_) | Self::Field(_) | Self::With(_) => "Structure",
            Self::Switch(_) | Self::Equal(_) => "Enumeration",
            Self::Collection(_, DataType::List(_) | DataType::Set(_) | DataType::Map(..))
            | Self::Gather(..)
            | Self::Several(Several::List(..)) => "Collection",
            Self::Collection(Operation::Show | Operation::ToInteger | Operation::ToFloat, _) => {
                "Conversion"
            }
            Self::Collection(..) | Self::Several(Several::Text(_)) => "Text",
            Self::Reference(_) => "Function",
            Self::Send(..) => "Network",
            Self::Row(_) | Self::Rows(_) => "Data",
            Self::Timeline(_) => "Async",
            Self::Compose(_) | Self::Decompose(_) | Self::Operate(..) => "Math",
            Self::Same(_) => "Logic",
            Self::Emit(_) => "Signal",
            Self::Await(_) => "Async",
            Self::Listen(_) => "Signals",
            Self::Unknown(_) => "Unknown",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Damage => "Entry point for the damage-received event.",
            Self::Health => "Reads the current character health as an f64 value.",
            Self::Subtract => "Subtracts B from A. Evaluated on demand through its data output.",
            Self::SetHealth => "Sets the character health and continues execution.",
            Self::Compare => "Compares A with B and returns a Boolean.",
            Self::Branch => "Executes the True or False output according to the Boolean condition.",
            Self::Death => "Invokes the character death handler.",
            Self::Print => "Writes a message and continues execution.",
            Self::Constant => "Provides a typed floating-point literal.",
            Self::Add => "Adds A and B.",
            Self::Multiply => "Multiplies A by B.",
            Self::Boolean => "Provides a Boolean literal.",
            Self::Delay => "Continues execution after the given seconds.",
            Self::Reroute | Self::Relay(_) => "Routes a connection without changing its value.",
            Self::Function => "Sample function node. It is not a call to a declared function.",
            Self::Macro => "Sample macro node. It is not a use of a declared macro.",
            Self::Literal(_) => "A constant value of the shown type.",
            Self::AddInteger => "Adds two i64 values.",
            Self::SubtractInteger => "Subtracts B from A, both i64.",
            Self::MultiplyInteger => "Multiplies two i64 values.",
            Self::DivideInteger => {
                "Divides A by B, rounding toward zero. Faults when B is zero or the result overflows."
            }
            Self::RemainderInteger => {
                "Remainder of A divided by B, with the sign of A. Faults when B is zero."
            }
            Self::Divide => "Divides A by B. Faults when B is zero or the result is not finite.",
            Self::Remainder => {
                "Remainder of A divided by B, with the sign of A. Faults when B is zero."
            }
            Self::DivideOrInteger => {
                "Divides A by B; gives Fallback when B is zero. Faults only on overflow."
            }
            Self::DivideOr => {
                "Divides A by B; gives Fallback when B is zero. Faults only when the result is not finite."
            }
            Self::Minimum => "The lesser of A and B.",
            Self::Maximum => "The greater of A and B.",
            Self::Clamp => "Value, never below Min nor above Max. Max wins when they cross.",
            Self::Truncate => "Converts an f64 to i64, toward zero. Faults when it does not fit.",
            Self::Floor => "Converts an f64 to i64, rounding down. Faults when it does not fit.",
            Self::Ceiling => "Converts an f64 to i64, rounding up. Faults when it does not fit.",
            Self::Round => {
                "Converts an f64 to i64, to the nearest, halves away from zero. Faults when it does not fit."
            }
            Self::Not => "True when the Boolean is false.",
            Self::And => "True when A and B are. B is evaluated only when A is true.",
            Self::Or => "True when A or B is. B is evaluated only when A is false.",
            Self::Select(_) => {
                "Gives True or False according to the condition. Only the chosen one is evaluated."
            }
            Self::Relate(..) => "Compares A with B and gives a Boolean.",
            Self::CancelWaits => {
                "Cancels every continuation this instance has waiting, then continues."
            }
            Self::ToFloat => "Converts an i64 to f64. Large magnitudes lose precision.",
            Self::Flow(flow) => flow.description(),
            Self::Merge => "Continues when execution arrives through either input.",
            Self::Get(_) => "Reads a declared variable.",
            Self::Set(_) => "Writes a declared variable and continues execution.",
            Self::Call(_) => "Calls a declared function with the arguments on its inputs.",
            Self::Parent(_) => "Runs the function this one replaces, as the same object.",
            Self::Refer(refer) => refer.description(),
            Self::Service(service, _) => service.description(),
            Self::Entry(_) => "Starts the body of the function and provides its parameters.",
            Self::Return(_) => "Ends the function and hands back its results.",
            Self::Make(_) => "Builds a value of the structure from one value per field.",
            Self::Break(_) => "Provides each field of a structure value on its own output.",
            Self::Field(_) => "Reads one field of a structure value.",
            Self::With(_) => "Copies a structure value with one field replaced.",
            Self::Switch(_) => "Continues through the output of the case the value holds.",
            Self::Equal(_) => "True when both values hold the same case.",
            Self::Collection(operation, _) => operation.description(),
            Self::Gather(gather, _) => gather.description(),
            Self::Several(several) => several.description(),
            Self::Send(to, _) => to.description(),
            Self::Reference(_) => {
                "The function of the object, as a Callable to hand to the engine. It does not keep the object alive."
            }
            Self::Row(_) => {
                "The row of the table with that name, and whether there is one. Without it, the fields are as the structure starts them."
            }
            Self::Rows(_) => "The names of the rows of the table, in order.",
            Self::Timeline(_) => {
                "Moves the timeline of this object through its inputs. Its events, Update and Finished start here while it plays, and the values are those of its current time."
            }
            Self::Compose(_) => {
                "Puts together a value from its numbers. Faults when one does not fit."
            }
            Self::Decompose(_) => "Provides each number of the value on its own output.",
            Self::Operate(..) => {
                "Works on every part of the value. Faults when a part of the result is not a number that fits."
            }
            Self::Same(_) => "True when both values are equal.",
            Self::Emit(_) => "Emits a declared signal and continues execution.",
            Self::Handler(_) => "Starts here each time the declared signal is received.",
            Self::Await(_) => {
                "Waits until Source emits the signal, or this object when nothing is connected. Exactly one way continues: Completed with what the signal carried, Timed out after the limit of seconds when it is above zero, or Source lost when the object is gone."
            }
            Self::Listen(link) => link.description(),
            Self::Expand(_) => "One use of a macro. Its body is expanded in place when compiled.",
            Self::Inputs(_) => "The values and execution paths that enter the macro.",
            Self::Outputs(_) => "The values and execution paths that leave the macro.",
            Self::Unknown(_) => {
                "This version does not know this node. It is kept as it is and cannot be compiled."
            }
        }
    }
}
