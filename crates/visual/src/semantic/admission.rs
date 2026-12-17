//! The invariants of a symbol table. Commands, reading and writing all admit
//! declarations through this one check.

use super::{MAX_PORTS, MAX_SYMBOLS, Scope, Symbols};
use crate::document::{GraphId, same_name};
use crate::graph::SymbolId;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SymbolError {
    InvalidName,
    NameTaken,
    FunctionName,
    DuplicateIdentity,
    IdentityOrder,
    CounterTooLow,
    MissingGraph,
    SharedGraph,
    MissingFunction,
    TooManySymbols,
    TooManyPorts,
    InvalidDefault,
}

impl SymbolError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::InvalidName => {
                "A name starts with a letter or _ and continues with letters, digits or _ (64 at most)."
            }
            Self::NameTaken => "That name is already declared where it would be visible.",
            Self::FunctionName => {
                "A function graph is named like the function: letters, digits and _, not starting with a digit."
            }
            Self::DuplicateIdentity => "Two declarations share one identity.",
            Self::IdentityOrder => "Declarations must be stored in ascending identity order.",
            Self::CounterTooLow => "The declaration counter is below a stored identity.",
            Self::MissingGraph => "A function refers to a graph the document does not have.",
            Self::SharedGraph => "Two functions claim the same graph.",
            Self::MissingFunction => "A local variable belongs to a function that is not declared.",
            Self::TooManySymbols => "The document exceeds 4096 declarations.",
            Self::TooManyPorts => "A function takes at most 32 parameters and 32 results.",
            Self::InvalidDefault => "Text values are limited to 4096 characters.",
        }
    }
}

/// The canonical rule for declared names: a letter or `_`, then letters,
/// digits or `_`, at most 64 characters, and not `_` alone.
pub fn valid_identifier(name: &str) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    (first.is_alphabetic() || first == '_')
        && name != "_"
        && name.chars().count() <= 64
        && characters.all(|next| next.is_alphanumeric() || next == '_')
}

impl Symbols {
    /// Check every invariant of the table against the graphs of its document.
    ///
    /// Names follow one policy without shadowing: members and functions share
    /// the document namespace, and the parameters, results and locals of a
    /// function share that function's namespace and may not repeat a document
    /// name. Different functions may reuse a name.
    pub fn admit<'a>(
        &self,
        graph_name: impl Fn(GraphId) -> Option<&'a str>,
        next_symbol: u32,
    ) -> Result<(), SymbolError> {
        if self.variables.len() + self.functions.len() > MAX_SYMBOLS {
            return Err(SymbolError::TooManySymbols);
        }
        ascending(self.variables.iter().map(|variable| variable.id))?;
        ascending(self.functions.iter().map(|function| function.id))?;
        let mut identities: Vec<SymbolId> = Vec::new();
        let mut document: Vec<&str> = Vec::new();
        for (index, function) in self.functions.iter().enumerate() {
            if function.inputs.len() > MAX_PORTS || function.outputs.len() > MAX_PORTS {
                return Err(SymbolError::TooManyPorts);
            }
            let name = graph_name(function.graph).ok_or(SymbolError::MissingGraph)?;
            if !valid_identifier(name) {
                return Err(SymbolError::FunctionName);
            }
            if self
                .functions
                .iter()
                .take(index)
                .any(|other| other.graph == function.graph)
            {
                return Err(SymbolError::SharedGraph);
            }
            declare(&mut document, name)?;
            identities.push(function.id);
        }
        for variable in &self.variables {
            if !valid_identifier(&variable.name) {
                return Err(SymbolError::InvalidName);
            }
            variable
                .default
                .admit()
                .map_err(|_| SymbolError::InvalidDefault)?;
            match variable.scope {
                Scope::Member => declare(&mut document, &variable.name)?,
                Scope::Local(owner) => {
                    self.function(owner).ok_or(SymbolError::MissingFunction)?;
                }
            }
            identities.push(variable.id);
        }
        for function in &self.functions {
            let mut scope = Vec::new();
            let ports = function.inputs.iter().chain(&function.outputs);
            for port in ports.clone() {
                port.default
                    .admit()
                    .map_err(|_| SymbolError::InvalidDefault)?;
                identities.push(port.id);
            }
            let names = ports
                .map(|port| &*port.name)
                .chain(self.locals(function.id).map(|local| &*local.name));
            for name in names {
                if !valid_identifier(name) {
                    return Err(SymbolError::InvalidName);
                }
                if document.iter().any(|other| same_name(other, name)) {
                    return Err(SymbolError::NameTaken);
                }
                declare(&mut scope, name)?;
            }
        }
        identities.sort_unstable();
        if identities
            .windows(2)
            .any(|pair| matches!(pair, [a, b] if a == b))
        {
            return Err(SymbolError::DuplicateIdentity);
        }
        if identities
            .last()
            .is_some_and(|last| last.number() >= next_symbol)
        {
            return Err(SymbolError::CounterTooLow);
        }
        Ok(())
    }
}

fn declare<'a>(names: &mut Vec<&'a str>, name: &'a str) -> Result<(), SymbolError> {
    if names.iter().any(|other| same_name(other, name)) {
        return Err(SymbolError::NameTaken);
    }
    names.push(name);
    Ok(())
}

fn ascending(mut ids: impl Iterator<Item = SymbolId>) -> Result<(), SymbolError> {
    let Some(mut previous) = ids.next() else {
        return Ok(());
    };
    for id in ids {
        if id == previous {
            return Err(SymbolError::DuplicateIdentity);
        }
        if id < previous {
            return Err(SymbolError::IdentityOrder);
        }
        previous = id;
    }
    Ok(())
}
