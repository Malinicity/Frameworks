//! What the engine can take of a signal: its name and what its parameters
//! carry. The editor offers, the model admits and the compiler checks by it.

use crate::graph::DataType;

/// Whether the engine has a form for values of `ty`. It has none for a
/// structure or a weak reference, not even as a part of a collection.
pub fn carried(ty: DataType) -> bool {
    match ty {
        DataType::Float | DataType::Integer | DataType::Boolean | DataType::Text => true,
        DataType::Enum(_) | DataType::Object(_) | DataType::Stored(_) | DataType::Builtin(_) => {
            true
        }
        DataType::Struct(_) | DataType::Weak(_) => false,
        DataType::List(of) => carried(of.ty()),
        DataType::Set(by) => carried(by.ty()),
        DataType::Map(by, of) => carried(by.ty()) && carried(of.ty()),
    }
}

/// Whether `name` is in snake case. The engine knows a signal by the name of
/// its Rust function, which is never spelled differently from the author's.
pub fn signal_name(name: &str) -> bool {
    let body = name.trim_matches('_');
    let plain = |held: char| held.is_ascii_lowercase() || held.is_ascii_digit() || held == '_';
    !body.is_empty() && !body.contains("__") && name.chars().all(plain)
}
