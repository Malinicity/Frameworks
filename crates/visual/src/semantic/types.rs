//! Declarations of types, signals, classes and macros.

use super::{ClassSort, Origin, Port, Source, Taken, Visibility};
use crate::document::{DocumentId, GraphId};
use crate::graph::{DataType, Element, Key, Literal, SymbolId};

/// Cases one enumeration may declare.
pub const MAX_CASES: usize = 256;

/// Fields one structure may declare, and so the columns of a table. It is not
/// the limit of a signature ([`crate::graph::MAX_PORTS`]): a signature is read
/// on a node, a row of a table is read in a grid. It is still bounded, as Make
/// shows each field as an input and keeps room for its connection.
pub const MAX_FIELDS: usize = 256;

/// A nominal value type. Its fields are ports: each has a persistent identity,
/// a name and a typed default, and their order is the order they are shown in.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Structure {
    pub id: SymbolId,
    pub name: Box<str>,
    /// Grows each time its fields change, so that a file written with one
    /// version is told from another.
    pub version: u32,
    pub fields: Vec<Port>,
    /// The fields that name a row of the table of another structure, in the order
    /// of their identities.
    pub row_links: Vec<RowLink>,
    pub source: Source,
}

/// A field of texts, or of one, whose values name rows of the table of the
/// structure `of`. An empty text names none.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RowLink {
    pub field: SymbolId,
    pub of: SymbolId,
}

impl Structure {
    /// The structure whose rows the field `field` names.
    pub fn linked(&self, field: SymbolId) -> Option<SymbolId> {
        let found = self.row_links.iter().find(|link| link.field == field);
        found.map(|link| link.of)
    }

    /// Whether a field of this type can name rows.
    pub const fn links(ty: DataType) -> bool {
        matches!(
            ty,
            DataType::Text | DataType::List(Element::Text) | DataType::Set(Key::Text)
        )
    }
}

/// One case of an enumeration. The discriminant is assigned once and never
/// given to another case, whatever is removed or reordered later.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Case {
    pub id: SymbolId,
    pub name: Box<str>,
    pub discriminant: i64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Enumeration {
    pub id: SymbolId,
    pub name: Box<str>,
    /// The next discriminant to assign. It only grows.
    pub next: u32,
    pub source: Source,
    pub cases: Vec<Case>,
}

impl Enumeration {
    pub fn case(&self, id: SymbolId) -> Option<&Case> {
        self.cases.iter().find(|case| case.id == id)
    }
}

/// A signal: a named event with a typed parameter list.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Signal {
    pub id: SymbolId,
    pub name: Box<str>,
    /// The class that declares it, or `None` for the document itself.
    pub owner: Option<SymbolId>,
    pub visibility: Visibility,
    pub parameters: Vec<Port>,
}

/// A nominal class. Its members are the declarations that name it as owner.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Class {
    pub id: SymbolId,
    pub name: Box<str>,
    /// A declared, imported or native class this one inherits from.
    pub base: Option<SymbolId>,
    pub sort: ClassSort,
    /// Whether it is the graph of an ability: it extends nothing and the
    /// ability system makes and runs its instances.
    pub ability: bool,
    /// The interfaces it has, declared or imported, in ascending order.
    pub implements: Vec<SymbolId>,
    /// The variables it inherits that start with another value in it, in
    /// ascending order.
    pub defaults: Vec<(SymbolId, Literal)>,
}

impl Class {
    pub const fn new(id: SymbolId, name: Box<str>) -> Self {
        Self {
            id,
            name,
            base: None,
            sort: ClassSort::Concrete,
            ability: false,
            implements: Vec::new(),
            defaults: Vec::new(),
        }
    }
}

/// A class declared by another document. It is referred to by both
/// identities; the name is what it was called when it was imported. The rest
/// is what was taken of it when it was last updated.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Import {
    pub id: SymbolId,
    pub name: Box<str>,
    pub document: DocumentId,
    /// The class. `None` for the functions of the document that belong to no
    /// class.
    pub symbol: Option<SymbolId>,
    /// The classes it inherited from, nearest first.
    pub lineage: Vec<Origin>,
    /// The engine classes it inherits from, nearest first.
    pub roots: Vec<Box<str>>,
    /// The interfaces its objects have, itself among them where it is one.
    pub implements: Vec<Origin>,
    pub members: Vec<Taken>,
    /// Members that could not be taken: their types belong to declarations
    /// this document has no name for.
    pub withheld: Vec<Box<str>>,
}

impl Import {
    /// The class of another document at `origin`, with nothing taken of it.
    pub(crate) const fn of_class(id: SymbolId, name: Box<str>, origin: Origin) -> Self {
        Self::of(id, name, origin.document, Some(origin.symbol))
    }

    pub(crate) const fn of(
        id: SymbolId,
        name: Box<str>,
        document: DocumentId,
        symbol: Option<SymbolId>,
    ) -> Self {
        Self {
            id,
            name,
            document,
            symbol,
            lineage: Vec::new(),
            roots: Vec::new(),
            implements: Vec::new(),
            members: Vec::new(),
            withheld: Vec::new(),
        }
    }

    /// Where the class is declared.
    pub const fn origin(&self) -> Option<Origin> {
        match self.symbol {
            Some(symbol) => Some(Origin {
                document: self.document,
                symbol,
            }),
            None => None,
        }
    }

    /// Whether only the class itself is known, and nothing of what it offers.
    pub const fn takes_nothing(&self) -> bool {
        self.lineage.is_empty()
            && self.roots.is_empty()
            && self.implements.is_empty()
            && self.members.is_empty()
            && self.withheld.is_empty()
    }
}

/// What a macro tunnel carries.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Carries {
    Execution,
    /// Data of the literal's type, with the value used while the tunnel is
    /// left unconnected.
    Data(Literal),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Tunnel {
    pub id: SymbolId,
    pub name: Box<str>,
    pub carries: Carries,
}

/// A macro or a collapsed graph, and the graph that holds its body.
///
/// A macro is named like its body graph and may be used anywhere. A collapsed
/// graph belongs to the graph it was collapsed from and keeps that scope.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Macro {
    pub id: SymbolId,
    pub graph: GraphId,
    /// The graph this was collapsed from. `None` for a reusable macro.
    pub parent: Option<GraphId>,
    pub inputs: Vec<Tunnel>,
    pub outputs: Vec<Tunnel>,
    pub source: Source,
}
