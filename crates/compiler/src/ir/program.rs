//! What a program declares: its types, its classes and all of it together.

use super::{Callee, Const, Function, Machine, Qual, Table, Timeline, Ty, Variant, Widget};
use crate::native::NativeClass;
use crate::origin::{SiteId, Sites};
use visual::graph::SymbolId;
use visual::semantic::{Hint, Holding, NativeSort, Requirement};

/// The class that holds the functions of one document that belong to no class.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Library {
    pub document: u128,
    pub name: String,
    pub site: SiteId,
}

/// A signal of a class: the one that declares it or one that inherits it.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct SignalId {
    pub owner: Qual,
    pub id: Qual,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Field {
    pub id: SymbolId,
    pub name: String,
    pub ty: Ty,
    /// The structure whose table holds the rows its values name.
    pub rows: Option<Qual>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Structure {
    pub id: Qual,
    pub name: String,
    pub fields: Vec<Field>,
    pub site: SiteId,
}

/// A structure that is kept in files.
#[derive(Clone, Debug, PartialEq)]
pub struct Saved {
    pub id: Qual,
    pub version: i64,
    /// What its fields are where a file does not have them.
    pub start: Const,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Case {
    pub id: SymbolId,
    pub name: String,
    pub discriminant: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Enumeration {
    pub id: Qual,
    pub name: String,
    pub cases: Vec<Case>,
    pub site: SiteId,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub id: Qual,
    pub name: String,
    pub ty: Ty,
    pub init: Const,
    pub shown: Option<Shown>,
}

/// How Godot shows a member.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Shown {
    pub name: String,
    pub hint: Hint,
    pub group: Option<String>,
    pub subgroup: Option<String>,
    /// The methods that read and write it, where the value itself is not.
    pub get: Option<Qual>,
    pub set: Option<Qual>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Signal {
    pub id: Qual,
    pub name: String,
    pub params: Vec<(String, Ty)>,
}

/// A class whole: what it declares after everything it inherits.
#[derive(Clone, Debug, PartialEq)]
pub struct Class {
    pub id: Qual,
    pub name: String,
    /// The class it inherits from, when its author names one.
    pub base: Option<Qual>,
    /// Whether it only exists to be inherited from: nothing is made of it.
    pub is_abstract: bool,
    /// Whether it is an interface, which classes that inherit from none of one
    /// another can have.
    pub is_interface: bool,
    /// The interfaces it has, with those of what it inherits.
    pub implements: Vec<Qual>,
    /// The classes an instance of it may be of, itself among them. Each is
    /// generated whole, so an instance is of exactly one.
    pub among: Vec<Qual>,
    /// The engine classes it inherits from, nearest first.
    pub engine: Vec<String>,
    /// What the engine requires of it.
    pub required: Vec<Requirement>,
    pub holding: Holding,
    pub members: Vec<Member>,
    pub signals: Vec<Signal>,
    pub timelines: Vec<Timeline>,
    /// The tree of controls its instances make, its own or inherited.
    pub widget: Option<Box<Widget>>,
    /// The state machine its instances animate by, its own or inherited.
    pub machine: Option<Box<Machine>>,
    pub site: SiteId,
}

/// The rows the ability graphs name, of each table, in the order their places
/// count.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RuleNames {
    pub effects: Vec<String>,
    pub tags: Vec<String>,
    pub attributes: Vec<String>,
}

impl RuleNames {
    /// The rows of the table of this structure.
    pub fn of(&self, table: &str) -> &[String] {
        match table {
            "Effect" => &self.effects,
            "Attribute" => &self.attributes,
            _ => &self.tags,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    /// Whether it works in the Godot editor and not in the game.
    pub tools: bool,
    /// The documents of the closure, in the order they were lowered.
    pub documents: Vec<u128>,
    /// The classes that show the functions of the documents to the engine.
    pub libraries: Vec<Library>,
    pub structures: Vec<Structure>,
    /// The structures it keeps in files, and those inside them.
    pub saved: Vec<Saved>,
    pub enumerations: Vec<Enumeration>,
    pub tables: Vec<Table>,
    /// Every table of the documents, for `crate::data`.
    pub declared: Vec<super::Declared>,
    /// Why `crate::data` cannot hold one of those tables.
    pub unreadable: Option<String>,
    pub classes: Vec<Class>,
    /// The classes that are graphs of abilities: structs of the core's trait,
    /// not classes of the engine.
    pub abilities: Vec<Qual>,
    /// What the nodes of those graphs name by its place.
    pub rules: RuleNames,
    /// The pure functions that the tables of the rules name.
    pub(crate) calculations: Vec<crate::calculations::Calculation>,
    /// What the program names of the engine.
    pub natives: Vec<NativeClass>,
    pub functions: Vec<Function>,
    pub sites: Sites,
    /// Operations that fault whenever they are evaluated, on a side that may not run.
    pub warnings: Vec<SiteId>,
}

impl Program {
    pub fn native(&self, id: Qual) -> Option<&NativeClass> {
        self.natives.iter().find(|item| item.id == id)
    }

    /// A signal of a class, whoever declares the class.
    pub fn signal(&self, signal: SignalId) -> Option<&Signal> {
        let signals = match self.native(signal.owner) {
            Some(native) => &native.signals,
            None => &self.class(signal.owner)?.signals,
        };
        signals.iter().find(|held| held.id == signal.id)
    }

    /// Whether an instance of `sub` is one of `of` too.
    pub fn inherits(&self, sub: Qual, of: Qual) -> bool {
        if let Some(wanted) = self.native(of) {
            if let Some(native) = self.native(sub) {
                return sub == of || native.lineage.contains(&wanted.name);
            }
            let class = self.class(sub);
            return class.is_some_and(|class| class.engine.contains(&wanted.name));
        }
        let mut at = Some(sub);
        for _ in 0..=self.classes.len() {
            let Some(class) = at else {
                break;
            };
            let held = self.class(class);
            if class == of || held.is_some_and(|held| held.implements.contains(&of)) {
                return true;
            }
            at = held.and_then(|held| held.base);
        }
        false
    }

    pub fn class(&self, id: Qual) -> Option<&Class> {
        self.classes.iter().find(|item| item.id == id)
    }

    pub fn timeline(&self, id: Qual) -> Option<&Timeline> {
        let mut all = self.classes.iter().flat_map(|class| &class.timelines);
        all.find(|held| held.id == id)
    }

    /// The name of `id` in the engine, when another extension gave it its
    /// class, which the binding then has no type for.
    pub fn extension_class(&self, id: Qual) -> Option<&str> {
        let held = self.native(id)?;
        matches!(held.sort, NativeSort::Script { .. }).then_some(held.name.as_str())
    }

    /// How an object of the class stays alive.
    pub fn holding(&self, id: Qual) -> Holding {
        match (self.class(id), self.native(id)) {
            (Some(held), _) => held.holding,
            (None, Some(held)) => held.holding,
            (None, None) => Holding::Identity,
        }
    }

    pub fn structure(&self, id: Qual) -> Option<&Structure> {
        self.structures.iter().find(|item| item.id == id)
    }

    pub fn enumeration(&self, id: Qual) -> Option<&Enumeration> {
        self.enumerations.iter().find(|item| item.id == id)
    }

    /// The classes that are generated.
    pub fn built(&self) -> impl Iterator<Item = &Class> + Clone {
        let plain = |class: &&Class| !class.is_abstract && !self.abilities.contains(&class.id);
        self.classes.iter().filter(plain)
    }

    /// Whether the class is a graph of an ability.
    pub fn is_ability(&self, id: Qual) -> bool {
        self.abilities.contains(&id)
    }

    /// The declared function `id` as `class` runs it.
    pub fn function(&self, id: Qual, class: Option<Qual>) -> Option<&Function> {
        let mut plain = self.functions.iter();
        plain.find(|item| item.variant == Variant::Plain && item.id == id && item.owner == class)
    }

    /// What a call enters.
    pub fn called(&self, callee: Callee) -> Option<&Function> {
        match callee {
            Callee::Function(id, class) => self.function(id, class),
            Callee::Any(id, reach) => {
                let mut all = self.functions.iter();
                all.find(|item| item.variant == Variant::Any(reach) && item.id == id)
            }
        }
    }
}
