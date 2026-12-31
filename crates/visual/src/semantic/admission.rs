//! The invariants of a symbol table. Commands, reading and writing all admit
//! declarations through this one check.

mod names;
mod needs;
mod said;

use super::{
    ClassSort, ContentError, MAX_CASES, MAX_DOMAIN, MAX_FIELDS, MAX_MARKS, MAX_NATIVE_NAME,
    MAX_PARAMETERS, MAX_PORTS, MAX_SYMBOLS, Macro, Structure, Symbols,
};
use crate::document::{GraphId, valid_graph_name};
use crate::graph::{DataType, LiteralError, SymbolId};

pub use names::valid_identifier;
pub(crate) use needs::Need;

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
    TooManyFields,
    TooManyCases,
    /// How a member is shown by Godot is not valid for it.
    InvalidExport,
    /// A class gives a beginning to a variable it does not inherit.
    InvalidStart,
    InvalidInterface,
    /// Something taken of another document does not say where each part of it
    /// comes from.
    MissingOrigin,
    /// A field names rows and cannot, or names those of no structure.
    RowLink,
    /// A value of the document is asked to be changed.
    ConstantValue,
    /// A signal is named otherwise than the engine can name it.
    SignalName,
    /// A signal is given a parameter of a type the engine cannot carry.
    SignalParameter,
    /// A signal is taken from its class, and the document cannot emit one.
    SignalOwner,
    /// An ability graph that extends something, is extended, has an interface
    /// or is only there to be inherited from.
    AbilityClass,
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
            Self::RowLink => {
                "A field that names rows is a text, or a list or set of texts, and names the rows of a structure of the document."
            }
            Self::ConstantValue => {
                "A value of the document is a constant: no instance owns it, so nothing changes it. Use a class variable or a local instead."
            }
            Self::SignalName => {
                "A signal is named in snake_case: lowercase ASCII letters, digits and single underscores."
            }
            Self::SignalParameter => {
                "A signal cannot carry a structure or a weak reference, not even inside a list, set or map."
            }
            Self::AbilityClass => {
                "An ability graph extends nothing, has no interfaces and is not abstract, and nothing extends it."
            }
            Self::SignalOwner => {
                "A signal belongs to a class: the document has no instance to emit it."
            }
            Self::TooManySymbols => "The document exceeds 4096 declarations.",
            Self::TooManyPorts => {
                "A signature side holds at most 32 parameters, 64 in a function of the document itself."
            }
            Self::TooManyFields => "A structure holds at most 256 fields.",
            Self::TooManyCases => "An enumeration holds at most 256 cases.",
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
        self.admit_needs(|graph| graph_name(graph).is_some())?;
        self.admit_shapes()?;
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

    fn admit_shapes(&self) -> Result<(), SymbolError> {
        let functions = self.functions.iter().map(|function| function.graph);
        let macros = self.macros.iter().map(|item| item.graph);
        let mut bodies: Vec<GraphId> = functions.chain(macros).collect();
        bodies.sort_unstable();
        if bodies
            .windows(2)
            .any(|pair| matches!(pair, [a, b] if a == b))
        {
            return Err(SymbolError::SharedGraph);
        }
        let sides = self.functions.iter().map(|f| {
            let most = match f.owner {
                Some(_) => MAX_PORTS,
                None => MAX_PARAMETERS,
            };
            (f.inputs.len(), f.outputs.len(), most)
        });
        let tunnels = self
            .macros
            .iter()
            .map(|m| (m.inputs.len(), m.outputs.len(), MAX_PORTS));
        let signals = (self.signals.iter()).map(|s| (s.parameters.len(), 0, MAX_PORTS));
        let mut widths = sides.chain(tunnels).chain(signals);
        if widths.any(|(inputs, outputs, most)| inputs.max(outputs) > most) {
            return Err(SymbolError::TooManyPorts);
        }
        let mut structures = self.structures.iter();
        if structures.any(|item| item.fields.len() > MAX_FIELDS) {
            return Err(SymbolError::TooManyFields);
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
        self.admit_row_links()?;
        let mut contents = self.contents.iter();
        contents.try_for_each(|held| held.admit().map_err(SymbolError::Content))?;
        self.admit_exports()?;
        self.admit_natives()
    }

    /// Each linked field is once, a text or a list or set of texts, and names a
    /// structure the document holds.
    fn admit_row_links(&self) -> Result<(), SymbolError> {
        for item in &self.structures {
            let links = &item.row_links;
            if !links.is_sorted_by(|a, b| a.field < b.field) {
                return Err(SymbolError::RowLink);
            }
            for link in links {
                let field = item.fields.iter().find(|port| port.id == link.field);
                let fits = field.is_some_and(|port| Structure::links(port.ty()));
                if !fits || self.structure(link.of).is_none() {
                    return Err(SymbolError::RowLink);
                }
            }
        }
        Ok(())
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

    /// What members and classes say that is not a need of theirs.
    fn admit_members(&self) -> Result<(), SymbolError> {
        for function in &self.functions {
            if !function.agrees() {
                return Err(SymbolError::MissingClass);
            }
            if function.overrides == Some(function.id) {
                return Err(SymbolError::MissingOverridden);
            }
        }
        for class in &self.classes {
            if !class.defaults.is_sorted_by(|a, b| a.0 < b.0) {
                return Err(SymbolError::InvalidStart);
            }
            if let Some(base) = class.base
                && self.lineage(base).any(|step| step == class.id)
            {
                return Err(SymbolError::InheritanceCycle);
            }
            let alone = class.base.is_none()
                && class.sort == ClassSort::Concrete
                && class.implements.is_empty()
                && class.defaults.is_empty();
            let base = class.base.and_then(|base| self.class(base));
            if class.ability && !alone || base.is_some_and(|base| base.ability) {
                return Err(SymbolError::AbilityClass);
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
