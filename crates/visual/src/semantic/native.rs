//! What a document has taken of the engine: the classes, singletons, value
//! types and scripts it names, with the members it uses as they were when they
//! were taken.
//!
//! A native member has an identity of its own in the document and the same
//! shape as a member taken of another document, so its nodes are ordinary Get,
//! Set, Call, Emit and Handler nodes. The compiler reads only this record; that
//! it still matches the installed engine is checked when a library is built.

use super::{Shape, Symbols};
use crate::graph::{Builtin, DataType, SymbolId};

/// Longest name the engine gives anything a document records.
pub const MAX_NATIVE_NAME: usize = 256;
/// Cases a native enumeration may have.
pub const MAX_DOMAIN: usize = 1_024;

/// How a reference to an instance of a class is kept.
#[derive(Clone, Copy, Debug, Default, Eq, Ord, PartialEq, PartialOrd)]
pub enum Holding {
    /// By identity: it does not keep the object alive and is checked when used.
    #[default]
    Identity,
    /// By count: the object lives while something holds it.
    Counted,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NativeSort {
    Class,
    /// An engine class with one instance everybody shares.
    Singleton,
    /// A value type of the engine.
    Builtin,
    /// The functions that belong to no class.
    Utility,
    /// A class the binding has no type for: one a script of the project
    /// declares, or one of another extension, which has no path.
    Script {
        uid: Box<str>,
        path: Box<str>,
        /// The nearest class of the engine it inherits from.
        engine: Box<str>,
    },
}

/// Whether `name` is a class of the engine that loads, edits or runs code of a
/// scripting language.
pub fn is_scripting_class(name: &str) -> bool {
    matches!(
        name,
        "Script"
            | "ScriptExtension"
            | "ScriptLanguage"
            | "ScriptLanguageExtension"
            | "ScriptCreateDialog"
            | "ScriptEditor"
            | "ScriptEditorBase"
            | "EditorScript"
            | "EditorScriptPicker"
            | "CSharpScript"
            | "Expression"
    ) || name.starts_with("GDScript")
}

/// The one criterion of what is of a scripting language: a class written in a
/// script (one with a file), or an engine class that is one of the above or
/// inherits from one. Nothing new offers it and what relies on it is not
/// compiled; a document that holds it keeps it.
pub fn is_scripting<S: AsRef<str>>(sort: &NativeSort, name: &str, lineage: &[S]) -> bool {
    matches!(sort, NativeSort::Script { path, .. } if !path.is_empty())
        || is_scripting_class(name)
        || lineage.iter().any(|held| is_scripting_class(held.as_ref()))
}

/// A function the engine does not supply: a class that extends the one that
/// states it must have its own.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Requirement {
    pub name: Box<str>,
    /// Whether the engine asks an object it does not expect to change.
    pub constant: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Native {
    pub id: SymbolId,
    /// What the engine calls it.
    pub name: Box<str>,
    pub sort: NativeSort,
    pub holding: Holding,
    /// The engine classes it inherits from, nearest first.
    pub lineage: Vec<Box<str>>,
    /// The functions a class that extends it must have of its own.
    pub required: Vec<Requirement>,
    /// The members the document uses, ascending by identity.
    pub members: Vec<NativeMember>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NativeMember {
    pub id: SymbolId,
    pub name: Box<str>,
    /// The digest of the signature as it was taken.
    pub revision: u64,
    pub route: Route,
    pub shape: Shape,
}

/// Whether a function needs an instance of its owner.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Receiver {
    #[default]
    Instance,
    Static,
}

impl Symbols {
    /// Whether a member is found by its name while the game runs, so that a
    /// wrong one is a fault there and not an error before.
    pub fn is_dynamic(&self, id: SymbolId) -> bool {
        self.native_member(id).is_some_and(|(native, member)| {
            member.route == Route::Stated || matches!(native.sort, NativeSort::Script { .. })
        })
    }
}

/// Who may put a function of their own in the place of one.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Dispatch {
    /// The classes of the project that extend its own.
    #[default]
    Project,
    /// Retired: those and a script of the instance. Only read from a document
    /// saved with it, and refused when compiled.
    Scripts,
}

/// How a native member is reached.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Route {
    /// By its name alone: a signal or a constant.
    Name,
    Method {
        receiver: Receiver,
        /// The engine calls it on the object, and a class may define it.
        overridable: bool,
        /// Called by name with checked arguments, because its signature is not
        /// known to the binding.
        dynamic: bool,
    },
    /// By its name, with the signature the author of the document gives it.
    Stated,
    /// Through the methods that read and write it.
    Property {
        getter: Box<str>,
        /// Empty for a property that is only read.
        setter: Box<str>,
        index: Option<Index>,
        passing: Passing,
    },
}

/// The constant argument the accessors of an indexed property take.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Index {
    pub value: i64,
    pub passing: Passing,
}

/// The widths of whole numbers the engine has besides the one of the language.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Width {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    U64,
}

impl Width {
    pub const fn word(self) -> &'static str {
        match self {
            Self::I8 => "i8",
            Self::U8 => "u8",
            Self::I16 => "i16",
            Self::U16 => "u16",
            Self::I32 => "i32",
            Self::U32 => "u32",
            Self::U64 => "u64",
        }
    }
}

/// How a value is converted where it crosses to the engine. The type of the
/// language says what the value is; this says how the engine spells it.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Passing {
    #[default]
    Natural,
    /// A single-precision number.
    Single,
    /// A whole number of another width than that of the language.
    Narrow(Width),
    /// A set of bits the engine names.
    Flags,
    /// A list in one of the packed forms of the engine, with numbers of 64
    /// bits if it holds numbers.
    Packed,
    /// A packed list of numbers of 32 bits.
    Short,
    /// A packed list of bytes.
    Bytes,
    /// A list or a map whose items the engine does not type.
    Untyped,
    /// An object that cannot be null.
    Required,
    /// A value of any type.
    Variant,
}

impl Passing {
    pub const ALL: [Self; 16] = [
        Self::Natural,
        Self::Single,
        Self::Narrow(Width::I8),
        Self::Narrow(Width::U8),
        Self::Narrow(Width::I16),
        Self::Narrow(Width::U16),
        Self::Narrow(Width::I32),
        Self::Narrow(Width::U32),
        Self::Narrow(Width::U64),
        Self::Flags,
        Self::Packed,
        Self::Short,
        Self::Bytes,
        Self::Untyped,
        Self::Required,
        Self::Variant,
    ];

    /// The stable word of this form in documents. The natural one is unsaid.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Natural => "natural",
            Self::Single => "single",
            Self::Narrow(width) => width.word(),
            Self::Flags => "flags",
            Self::Packed => "packed",
            Self::Short => "short",
            Self::Bytes => "bytes",
            Self::Untyped => "untyped",
            Self::Required => "required",
            Self::Variant => "variant",
        }
    }

    pub fn of_word(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|form| form.word() == word)
    }
}

impl Native {
    pub fn member(&self, id: SymbolId) -> Option<&NativeMember> {
        self.members.iter().find(|member| member.id == id)
    }

    /// Whether it is of a scripting language (see [`is_scripting`]).
    pub fn is_scripting(&self) -> bool {
        is_scripting(&self.sort, &self.name, &self.lineage)
    }

    /// Its own name and those of the classes it inherits from, nearest first.
    fn names(&self) -> Vec<&str> {
        let own = std::iter::once(&*self.name);
        own.chain(self.lineage.iter().map(|name| &**name)).collect()
    }

    /// The type of an instance of this, for the sorts that have instances.
    pub fn instance(&self) -> Option<DataType> {
        match self.sort {
            NativeSort::Class | NativeSort::Script { .. } => Some(DataType::Object(self.id)),
            NativeSort::Builtin if &*self.name == crate::catalog::TEXT => Some(DataType::Text),
            NativeSort::Builtin => Builtin::of_label(&self.name).map(DataType::Builtin),
            NativeSort::Singleton | NativeSort::Utility => None,
        }
    }
}

impl NativeMember {
    /// Whether the member belongs to one instance of its owner.
    pub const fn needs_instance(&self) -> bool {
        match (&self.route, &self.shape) {
            (_, Shape::Constant(_)) => false,
            (Route::Method { receiver, .. }, _) => matches!(receiver, Receiver::Instance),
            _ => true,
        }
    }

    pub const fn is_overridable(&self) -> bool {
        matches!(
            self.route,
            Route::Method {
                overridable: true,
                ..
            }
        )
    }
}

/// What a class that names no base inherits from, nearest first.
const ROOTS: [&str; 2] = ["Node", "Object"];

/// What the instances of an ability graph are, whatever the graph says.
const ABILITY_ROOTS: [&str; 2] = ["RefCounted", "Object"];

impl Symbols {
    pub fn native(&self, id: SymbolId) -> Option<&Native> {
        self.natives.iter().find(|native| native.id == id)
    }

    /// The native member `id`, with its owner.
    pub fn native_member(&self, id: SymbolId) -> Option<(&Native, &NativeMember)> {
        self.natives
            .iter()
            .find_map(|native| Some((native, native.member(id)?)))
    }

    /// The native class the document knows as `name`.
    pub fn native_named(&self, name: &str) -> Option<&Native> {
        let class =
            |native: &&Native| matches!(native.sort, NativeSort::Class | NativeSort::Script { .. });
        let mut natives = self.natives.iter().filter(class);
        natives.find(|native| &*native.name == name)
    }

    /// The nearest of `names` the document has a record of.
    pub(super) fn nearest<'n>(&self, mut names: impl Iterator<Item = &'n str>) -> Option<SymbolId> {
        names.find_map(|name| Some(self.native_named(name)?.id))
    }

    /// The nearest native class of one that names no base.
    pub(super) fn root(&self) -> Option<SymbolId> {
        self.nearest(ROOTS.into_iter())
    }

    /// The engine classes `class` inherits from, nearest first, whether or not
    /// the document has a record of them.
    pub fn engine_lineage(&self, class: SymbolId) -> Vec<&str> {
        let roots = || Vec::from(ROOTS);
        let of_import = |id: SymbolId| {
            let import = self.import(id)?;
            let names: Vec<&str> = import.roots.iter().map(|name| &**name).collect();
            Some(if names.is_empty() { roots() } else { names })
        };
        if let Some(native) = self.native(class) {
            return native.names();
        }
        let last = self.lineage(class).last();
        if last
            .and_then(|last| self.class(last))
            .is_some_and(|found| found.ability)
        {
            return Vec::from(ABILITY_ROOTS);
        }
        let base = match last.and_then(|last| self.class(last)) {
            Some(found) => found.base,
            None => Some(class),
        };
        let Some(base) = base else {
            return roots();
        };
        match self.native(base) {
            Some(native) => native.names(),
            None => of_import(base).into_iter().flatten().collect(),
        }
    }

    /// What the engine requires of a class that extends what `class` does.
    pub fn required_methods(&self, class: SymbolId) -> &[Requirement] {
        let last = self.lineage(class).last();
        let base = last.and_then(|last| self.native(self.class(last)?.base?));
        base.map_or(&[][..], |base| &base.required)
    }

    /// The names of the functions the engine requires of `class` that neither
    /// it nor a class it inherits from has.
    pub fn missing_methods(&self, class: SymbolId) -> impl Iterator<Item = &str> {
        let lineage: Vec<SymbolId> = self.lineage(class).collect();
        let required = self.required_methods(class).iter();
        required.map(|held| &*held.name).filter(move |name| {
            let implements = |function: &super::Function| {
                let owned = function.owner.is_some_and(|owner| lineage.contains(&owner));
                let target = function.overrides.and_then(|id| self.native_member(id));
                owned && target.is_some_and(|(_, member)| &*member.name == *name)
            };
            let inherited = |import: &super::Import| {
                let of = lineage.last().and_then(|last| self.class(*last)?.base);
                let mut members = import.members.iter();
                of == Some(import.id)
                    && members.any(|held| {
                        &*held.name == *name && matches!(held.shape, super::Shape::Function { .. })
                    })
            };
            !self.functions.iter().any(implements) && !self.imports.iter().any(inherited)
        })
    }

    /// How a reference to an instance of `class` is kept.
    pub fn holding(&self, class: SymbolId) -> Holding {
        if let Some(native) = self.native(class) {
            return native.holding;
        }
        if self.engine_lineage(class).contains(&COUNTED) {
            Holding::Counted
        } else {
            Holding::Identity
        }
    }
}

/// The engine class whose instances are kept by count.
const COUNTED: &str = "RefCounted";
