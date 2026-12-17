//! The invariants of a symbol table. Commands, reading and writing all admit
//! declarations through this one check.

mod names;

use super::{Carries, MAX_CASES, MAX_PORTS, MAX_SYMBOLS, Port, Scope, Symbols};
use crate::document::GraphId;
use crate::graph::{DataType, Literal, LiteralError, SymbolId};

pub use names::valid_identifier;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SymbolError {
    InvalidName,
    NameTaken,
    FunctionName,
    MacroName,
    DuplicateIdentity,
    IdentityOrder,
    CounterTooLow,
    MissingGraph,
    SharedGraph,
    MissingFunction,
    MissingClass,
    MissingBase,
    InheritanceCycle,
    MissingOverridden,
    WrongKind,
    ValueCycle,
    MissingCase,
    MissingField,
    FieldType,
    Discriminant,
    TooManySymbols,
    TooManyPorts,
    TooManyCases,
    InvalidDefault(LiteralError),
}

impl SymbolError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::InvalidName => {
                "A name starts with a letter or _ and continues with letters, digits or _ (64 at most)."
            }
            Self::NameTaken => "That name is already declared where it would be visible.",
            Self::FunctionName => {
                "A function graph is named like the function: letters, digits and _, not starting with a digit. A class function is named Class.function."
            }
            Self::MacroName => {
                "A macro graph is named like the macro: letters, digits and _, not starting with a digit."
            }
            Self::DuplicateIdentity => "Two declarations share one identity.",
            Self::IdentityOrder => "Declarations must be stored in ascending identity order.",
            Self::CounterTooLow => "The declaration counter is below a stored identity.",
            Self::MissingGraph => "A declaration refers to a graph the document does not have.",
            Self::SharedGraph => "Two declarations claim the same graph.",
            Self::MissingFunction => "A local variable belongs to a function that is not declared.",
            Self::MissingClass => "A member belongs to a class that is not declared.",
            Self::MissingBase => "A class inherits from something that is not a class.",
            Self::InheritanceCycle => "A class cannot inherit from itself, directly or indirectly.",
            Self::MissingOverridden => "A function overrides a function that is not declared.",
            Self::WrongKind => "A type refers to a declaration of another kind.",
            Self::ValueCycle => {
                "A structure cannot contain itself by value. Hold it in a list or behind an object reference."
            }
            Self::MissingCase => "A value names a case its enumeration does not have.",
            Self::MissingField => "A value names a field its structure does not have.",
            Self::FieldType => "A value of a field does not have the field's type.",
            Self::Discriminant => "Enumeration discriminants must be unique and below the counter.",
            Self::TooManySymbols => "The document exceeds 4096 declarations.",
            Self::TooManyPorts => {
                "A signature side or a structure holds at most 32 parameters or fields."
            }
            Self::TooManyCases => "An enumeration holds at most 64 cases.",
            Self::InvalidDefault(error) => error.message(),
        }
    }
}

impl Symbols {
    /// Check every invariant of the table against the graphs of its document.
    ///
    /// A reference from a type to a declaration that was deleted is admitted
    /// and diagnosed, provided its identity is already spent; a reference to a
    /// declaration of another kind is not.
    pub fn admit<'a>(
        &self,
        graph_name: impl Fn(GraphId) -> Option<&'a str>,
        next_symbol: u32,
    ) -> Result<(), SymbolError> {
        if self.len() > MAX_SYMBOLS {
            return Err(SymbolError::TooManySymbols);
        }
        self.admit_identities(next_symbol)?;
        self.admit_shapes(&graph_name)?;
        self.admit_members()?;
        self.admit_types(next_symbol)?;
        if self.has_value_cycle() {
            return Err(SymbolError::ValueCycle);
        }
        self.admit_names(&graph_name)
    }

    fn admit_shapes<'a>(
        &self,
        graph_name: &impl Fn(GraphId) -> Option<&'a str>,
    ) -> Result<(), SymbolError> {
        let mut bodies: Vec<GraphId> = Vec::new();
        let functions = self.functions.iter().map(|function| function.graph);
        for graph in functions.chain(self.macros.iter().map(|item| item.graph)) {
            graph_name(graph).ok_or(SymbolError::MissingGraph)?;
            bodies.push(graph);
        }
        bodies.sort_unstable();
        if bodies
            .windows(2)
            .any(|pair| matches!(pair, [a, b] if a == b))
        {
            return Err(SymbolError::SharedGraph);
        }
        let sides = self
            .functions
            .iter()
            .map(|f| (f.inputs.len(), f.outputs.len()));
        let tunnels = self
            .macros
            .iter()
            .map(|m| (m.inputs.len(), m.outputs.len()));
        let signals = self.signals.iter().map(|s| (s.parameters.len(), 0));
        let fields = self.structures.iter().map(|s| (s.fields.len(), 0));
        let mut widths = sides.chain(tunnels).chain(signals).chain(fields);
        if widths.any(|(inputs, outputs)| inputs.max(outputs) > MAX_PORTS) {
            return Err(SymbolError::TooManyPorts);
        }
        for enumeration in &self.enumerations {
            if enumeration.cases.len() > MAX_CASES {
                return Err(SymbolError::TooManyCases);
            }
            let mut used: Vec<u32> = enumeration.cases.iter().map(|c| c.discriminant).collect();
            used.sort_unstable();
            let repeated = used.windows(2).any(|pair| matches!(pair, [a, b] if a == b));
            if repeated || used.last().is_some_and(|last| *last >= enumeration.next) {
                return Err(SymbolError::Discriminant);
            }
        }
        Ok(())
    }

    /// Owners, locals' functions, overridden functions and base classes.
    fn admit_members(&self) -> Result<(), SymbolError> {
        let owned = |owner: Option<SymbolId>| match owner {
            Some(class) if self.class(class).is_none() => Err(SymbolError::MissingClass),
            _ => Ok(()),
        };
        for function in &self.functions {
            owned(function.owner)?;
            if let Some(target) = function.overrides
                && (target == function.id || self.function(target).is_none())
            {
                return Err(SymbolError::MissingOverridden);
            }
        }
        for signal in &self.signals {
            owned(signal.owner)?;
        }
        for variable in &self.variables {
            match variable.scope {
                Scope::Member => {}
                Scope::Local(owner) => {
                    self.function(owner).ok_or(SymbolError::MissingFunction)?;
                }
                Scope::Class(owner) => owned(Some(owner))?,
            }
        }
        for class in &self.classes {
            let Some(base) = class.base else {
                continue;
            };
            if self.class(base).is_none() && self.import(base).is_none() {
                return Err(SymbolError::MissingBase);
            }
            if self.lineage(base).any(|step| step == class.id) {
                return Err(SymbolError::InheritanceCycle);
            }
        }
        Ok(())
    }

    fn admit_identities(&self, next_symbol: u32) -> Result<(), SymbolError> {
        ascending(self.variables.iter().map(|item| item.id))?;
        ascending(self.functions.iter().map(|item| item.id))?;
        ascending(self.structures.iter().map(|item| item.id))?;
        ascending(self.enumerations.iter().map(|item| item.id))?;
        ascending(self.signals.iter().map(|item| item.id))?;
        ascending(self.classes.iter().map(|item| item.id))?;
        ascending(self.imports.iter().map(|item| item.id))?;
        ascending(self.macros.iter().map(|item| item.id))?;
        let mut identities: Vec<SymbolId> = Vec::new();
        self.each_identity(|id| identities.push(id));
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

    /// Every identity the table assigns, including those of ports, fields,
    /// cases and tunnels.
    pub fn each_identity(&self, mut visit: impl FnMut(SymbolId)) {
        for variable in &self.variables {
            visit(variable.id);
        }
        for function in &self.functions {
            visit(function.id);
            for port in function.inputs.iter().chain(&function.outputs) {
                visit(port.id);
            }
        }
        for structure in &self.structures {
            visit(structure.id);
            structure.fields.iter().for_each(|field| visit(field.id));
        }
        for enumeration in &self.enumerations {
            visit(enumeration.id);
            enumeration.cases.iter().for_each(|case| visit(case.id));
        }
        for signal in &self.signals {
            visit(signal.id);
            signal.parameters.iter().for_each(|port| visit(port.id));
        }
        for class in &self.classes {
            visit(class.id);
        }
        for import in &self.imports {
            visit(import.id);
            for member in &import.members {
                visit(member.id);
                member.shape.ports().for_each(|taken| visit(taken.port.id));
            }
        }
        for item in &self.macros {
            visit(item.id);
            for tunnel in item.inputs.iter().chain(&item.outputs) {
                visit(tunnel.id);
            }
        }
    }

    /// Every typed default the table holds.
    pub fn each_default(&self) -> impl Iterator<Item = &Literal> {
        let ports = self.functions.iter();
        let ports = ports.flat_map(|f| f.inputs.iter().chain(&f.outputs));
        let fields = self.structures.iter().flat_map(|s| &s.fields);
        let parameters = self.signals.iter().flat_map(|s| &s.parameters);
        let tunnels = self.macros.iter();
        let tunnels = tunnels.flat_map(|m| m.inputs.iter().chain(&m.outputs));
        let carried = tunnels.filter_map(|tunnel| match &tunnel.carries {
            Carries::Data(value) => Some(value),
            Carries::Execution => None,
        });
        let taken = self.imports.iter().flat_map(|import| &import.members);
        let taken = taken.flat_map(|member| member.shape.defaults());
        let variables = self.variables.iter().map(|variable| &variable.default);
        let named = ports.chain(fields).chain(parameters);
        variables
            .chain(named.map(|port: &Port| &port.default))
            .chain(carried)
            .chain(taken)
    }

    fn admit_types(&self, next_symbol: u32) -> Result<(), SymbolError> {
        for value in self.each_default() {
            self.admit_type(value.data_type(), next_symbol)?;
            self.admit_value(value)?;
        }
        Ok(())
    }

    /// Whether `ty` may be written in a document with these declarations.
    pub fn admit_type(&self, ty: DataType, next_symbol: u32) -> Result<(), SymbolError> {
        if ty.nominals().any(|id| id.number() >= next_symbol) {
            return Err(SymbolError::CounterTooLow);
        }
        self.admit_named(ty)
    }

    /// Whether every identity `ty` mentions that is declared here is declared
    /// as what `ty` says it is, at every level.
    fn admit_named(&self, ty: DataType) -> Result<(), SymbolError> {
        let right = |id: SymbolId, matches: bool| {
            if !matches && self.declares(id) {
                Err(SymbolError::WrongKind)
            } else {
                Ok(())
            }
        };
        match ty {
            DataType::Float | DataType::Integer | DataType::Boolean | DataType::Text => Ok(()),
            DataType::Struct(id) => right(id, self.structure(id).is_some()),
            DataType::Enum(id) => right(id, self.enumeration(id).is_some()),
            DataType::Object(id) => {
                right(id, self.class(id).is_some() || self.import(id).is_some())
            }
            DataType::List(of) => self.admit_named(of.ty()),
            DataType::Set(by) => self.admit_named(by.ty()),
            DataType::Map(by, of) => {
                self.admit_named(by.ty())?;
                self.admit_named(of.ty())
            }
        }
    }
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
