#![forbid(unsafe_code)]
#![deny(clippy::panic, clippy::indexing_slicing)]

pub mod authoring;
pub mod catalog;
pub mod document;
pub mod graph;
pub mod semantic;

/// Probe of the boundary with Godot: the checks in `cargo xtask verify` load,
/// run and step through the one GDScript function emitted from this literal.
/// It is not a compiler backend and nothing compiles graphs through it; the
/// AOT compiler emits Rust only (canon 1.1).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct IntegerLiteral(i64);

impl IntegerLiteral {
    pub const fn new(value: i64) -> Self {
        Self(value)
    }
}

/// Detached generated source with a one-based source location.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GeneratedScript {
    source: String,
    expression_line: u32,
}

impl GeneratedScript {
    pub fn source(&self) -> &str {
        &self.source
    }

    pub const fn expression_line(&self) -> u32 {
        self.expression_line
    }
}

pub fn emit_integer(literal: IntegerLiteral) -> GeneratedScript {
    // Avoid representing the absolute magnitude of i64::MIN as a positive
    // integer token, which need not be accepted by a signed parser.
    let expression = if literal.0 == i64::MIN {
        "(-9223372036854775807 - 1)".to_owned()
    } else {
        literal.0.to_string()
    };
    let mut source = String::from("extends RefCounted\n\nfunc value() -> int:\n\treturn ");
    source.push_str(&expression);
    source.push('\n');
    GeneratedScript {
        source,
        expression_line: 4,
    }
}
