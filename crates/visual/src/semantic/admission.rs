//! The invariants of a symbol table. Commands, reading and writing all admit
//! declarations through this one check.

mod names;

use super::{
    Content, ContentError, MAX_CASES, MAX_DOMAIN, MAX_MARKS, MAX_NATIVE_NAME, MAX_PORTS,
    MAX_SYMBOLS, Macro, NativeSort, Scope, Symbols,
};
use crate::document::{GraphId, valid_graph_name};
use crate::graph::{DataType, LiteralError, SymbolId};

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
    /// How a member is shown by Godot is not valid for it.
    InvalidExport,
    /// A class gives a beginning to a variable it does not inherit.
    InvalidStart,
    InvalidInterface,
    /// Something taken of another document does not say where each part of it
    /// comes from.
    MissingOrigin,
    InvalidDefault(LiteralError),
    Content(ContentError),
}

impl SymbolError {
    pub const fn message(self) -> &'static str {
        match self {
            Self::InvalidName => {
                "A name starts with a letter or _ and continues with letters, digits or _ (64 at most)."
            }
            Self::NameTaken => {
                "That name is already declared where it would be visible; case is ignored."
            }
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
            Self::InvalidExport => {
                "Godot cannot show that member that way. Check its property name, range and hint."
            }
            Self::InvalidStart => {
                "A class can only start a variable it inherits, with a value of its type."
            }
            Self::InvalidInterface => {
                "An interface only states public functions, and extends nothing of the project. A class has each one once and inherits from none."
            }
            Self::MissingOrigin => {
                "A declaration of another document does not say what each of its parts is there."
            }
            Self::TooManySymbols => "The document exceeds 4096 declarations.",
            Self::TooManyPorts => {
                "A signature side or a structure holds at most 32 parameters or fields."
            }
            Self::TooManyCases => "An enumeration holds at most 64 cases.",
            Self::InvalidDefault(error) => error.message(),
            Self::Content(error) => error.message(),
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
        self.admit_interfaces()?;
        self.admit_types(next_symbol)?;
        let marks = &self.settings.marks;
        if marks.len() > MAX_MARKS {
            return Err(SymbolError::TooManySymbols);
        }
        if marks.iter().any(|mark| !valid_graph_name(&mark.name)) {
            return Err(SymbolError::InvalidName);
        }
        if let Some(library) = &self.settings.library {
            if !valid_identifier(library) {
                return Err(SymbolError::InvalidName);
            }
            let mut classes = self.classes.iter();
            if classes.any(|class| class.name.eq_ignore_ascii_case(library)) {
                return Err(SymbolError::NameTaken);
            }
        }
        if self.has_value_cycle() {
            return Err(SymbolError::ValueCycle);
        }
        self.admit_names(&graph_name).map_err(|fault| fault.error)
    }

    /// The names a table is refused for repeating or misspelling, as written.
    pub(crate) fn clash<'a>(
        &'a self,
        graph_name: impl Fn(GraphId) -> Option<&'a str>,
    ) -> Option<(&'a str, Option<&'a str>)> {
        if let Some(library) = self.settings.library.as_deref() {
            let mut classes = self.classes.iter();
            let same = classes.find(|class| class.name.eq_ignore_ascii_case(library));
            if let Some(class) = same {
                return Some((library, Some(&class.name)));
            }
        }
        self.admit_names(&graph_name).err()?.names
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
            let engine = enumeration.source.is_engine();
            let most = if engine { MAX_DOMAIN } else { MAX_CASES };
            if enumeration.cases.len() > most {
                return Err(SymbolError::TooManyCases);
            }
            let mut used: Vec<i64> = enumeration.cases.iter().map(|c| c.discriminant).collect();
            used.sort_unstable();
            let repeated = used.windows(2).any(|pair| matches!(pair, [a, b] if a == b));
            let assigned = 0..i64::from(enumeration.next);
            let spent = engine || used.iter().all(|held| assigned.contains(held));
            if repeated || !spent {
                return Err(SymbolError::Discriminant);
            }
        }
        let mut structures = self.structures.iter();
        let structures = structures.all(|item| item.source.fits(item.fields.len()));
        let mut enumerations = self.enumerations.iter();
        let enumerations = enumerations.all(|item| item.source.fits(item.cases.len()));
        let tunnels = |item: &Macro| item.inputs.len() + item.outputs.len();
        let macros = self.macros.iter();
        let macros = { macros }.all(|item| item.source.fits(tunnels(item)));
        if !structures || !enumerations || !macros {
            return Err(SymbolError::MissingOrigin);
        }
        let mut contents = self.contents.iter();
        contents.try_for_each(|held| held.admit().map_err(SymbolError::Content))?;
        self.admit_exports()?;
        self.admit_natives()
    }

    /// The names and sizes of what was taken of the engine.
    fn admit_natives(&self) -> Result<(), SymbolError> {
        let named = |name: &str| {
            let fits =
                name.chars().count() <= MAX_NATIVE_NAME && !name.chars().any(char::is_control);
            if fits && !name.is_empty() {
                Ok(())
            } else {
                Err(SymbolError::InvalidName)
            }
        };
        for native in &self.natives {
            named(&native.name)?;
            native.lineage.iter().try_for_each(|name| named(name))?;
            if native.members.len() > MAX_SYMBOLS || native.lineage.len() > MAX_SYMBOLS {
                return Err(SymbolError::TooManySymbols);
            }
            if !native.members.is_sorted_by(|a, b| a.id < b.id) {
                return Err(SymbolError::IdentityOrder);
            }
            for member in &native.members {
                named(&member.name)?;
                if member.shape.ports().count() > MAX_PORTS * 2 {
                    return Err(SymbolError::TooManyPorts);
                }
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
            if !function.agrees() {
                return Err(SymbolError::MissingClass);
            }
            if let Some(target) = function.overrides
                && (target == function.id || self.purity(target).is_none())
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
        for held in &self.contents {
            owned(held.owner())?;
        }
        for class in &self.classes {
            let held = class.defaults.iter();
            let starts = held.map(|(id, value)| self.starts(class.id, *id, value.data_type()));
            let ordered = class.defaults.is_sorted_by(|a, b| a.0 < b.0);
            if !ordered || !{ starts }.all(|starts| starts) {
                return Err(SymbolError::InvalidStart);
            }
            let Some(base) = class.base else {
                continue;
            };
            let native = self.native(base);
            let native = native.is_some_and(|item| matches!(item.sort, NativeSort::Class));
            let import = self.import(base).is_some_and(|held| held.symbol.is_some());
            if self.class(base).is_none() && !import && !native {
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
        ascending(self.contents.iter().map(|item| item.id))?;
        ascending(self.natives.iter().map(|item| item.id))?;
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

    fn admit_types(&self, next_symbol: u32) -> Result<(), SymbolError> {
        let rows = self.contents.iter().flat_map(Content::values);
        for value in self.each_default().chain(rows) {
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
            DataType::Builtin(_) => Ok(()),
            DataType::Object(id) | DataType::Weak(id) | DataType::Stored(id) => {
                right(id, self.is_class(id))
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
