//! Where generated code comes from.
//!
//! Every statement the compiler emits carries a [`SiteId`]: an index into a
//! table of [`Origin`]s that names the document, graph and node that produced
//! it, through every macro use that expanded it. Code that stands for no node
//! says what it stands for instead of borrowing a node's identity.

use std::collections::BTreeMap;
use visual::document::{DocumentId, GraphId};
use visual::graph::{NodeId, Pin, SymbolId};

/// Stable position in the table of sites of one compilation.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct SiteId(pub(crate) u32);

impl SiteId {
    pub const fn number(self) -> u32 {
        self.0
    }
}

/// A use of a macro or collapsed graph that a node was expanded through.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Use {
    pub graph: GraphId,
    pub node: NodeId,
}

/// What a part of a state tree or of a query is.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum PartKind {
    Rule,
    Task,
    Test,
}

/// A rule or a task of a state, or a test of a query, as its definition
/// writes it.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Part {
    pub kind: PartKind,
    /// Which it is, wherever it is moved; zero when it was never given one.
    pub id: u32,
    /// The place of its state; a test of a query is in none.
    pub state: u16,
    /// Its place among those of its kind there, as authored.
    pub at: u16,
}

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Origin {
    /// A node, reached through the macro uses in `through`, outermost first.
    Node {
        document: u128,
        graph: GraphId,
        node: NodeId,
        through: Box<[Use]>,
        /// The pin that is to blame, where it is known: the input a fault
        /// came through, or the pin a finding names.
        pin: Option<Pin>,
    },
    /// A declaration: a function signature, a structure, a class.
    Declaration { document: u128, symbol: SymbolId },
    /// A state of a state tree, by its place and its name in that tree.
    State {
        document: u128,
        symbol: SymbolId,
        state: u16,
        name: Box<str>,
    },
    /// A part of the state tree or query `symbol`.
    Part {
        document: u128,
        symbol: SymbolId,
        part: Part,
    },
    /// Glue the compiler needs that no single node stands for.
    Glue { document: u128, why: &'static str },
}

impl Origin {
    pub fn node(document: DocumentId, graph: GraphId, node: NodeId, through: &[Use]) -> Self {
        Self::Node {
            document: document.number(),
            graph,
            node,
            through: through.into(),
            pin: None,
        }
    }

    pub fn declaration(document: DocumentId, symbol: SymbolId) -> Self {
        Self::Declaration {
            document: document.number(),
            symbol,
        }
    }

    pub fn glue(document: DocumentId, why: &'static str) -> Self {
        Self::Glue {
            document: document.number(),
            why,
        }
    }

    /// The pin `pin` of the node, if it is one.
    #[must_use]
    pub fn input(&self, wanted: Pin) -> Self {
        let mut held = self.clone();
        if let Self::Node { pin, .. } = &mut held {
            *pin = Some(wanted);
        }
        held
    }

    /// The document it is in.
    pub const fn document(&self) -> u128 {
        match self {
            Self::Node { document, .. }
            | Self::Declaration { document, .. }
            | Self::State { document, .. }
            | Self::Part { document, .. }
            | Self::Glue { document, .. } => *document,
        }
    }
}

/// The deduplicated origins of one compilation. Sites are numbered in the
/// order they are first asked for, which follows the program and not the
/// layout of the graph.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Sites {
    origins: Vec<Origin>,
    /// Where each origin is, so that asking again does not search. Its order
    /// numbers nothing.
    index: BTreeMap<Origin, SiteId>,
}

impl Sites {
    pub fn intern(&mut self, origin: Origin) -> SiteId {
        if let Some(id) = self.index.get(&origin) {
            return *id;
        }
        let id = SiteId(number(self.origins.len()));
        self.index.insert(origin.clone(), id);
        self.origins.push(origin);
        id
    }

    /// The site of the input `pin` of the node at `site`, or that of the node
    /// when nobody asked for one of it.
    pub fn input(&self, site: SiteId, pin: Pin) -> SiteId {
        let named = self.get(site).map(|origin| origin.input(pin));
        let found = named.and_then(|origin| self.index.get(&origin).copied());
        match found {
            Some(found) => found,
            None => site,
        }
    }

    pub fn get(&self, site: SiteId) -> Option<&Origin> {
        let index = usize::try_from(site.0).ok()?;
        self.origins.get(index)
    }

    pub fn iter(&self) -> impl Iterator<Item = (SiteId, &Origin)> {
        let numbered = self.origins.iter().enumerate();
        numbered.map(|(index, origin)| (SiteId(number(index)), origin))
    }

    pub fn len(&self) -> usize {
        self.origins.len()
    }

    pub fn is_empty(&self) -> bool {
        self.origins.is_empty()
    }
}

/// What the frame at a line keeps of the instance its function runs for.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ReceiverRole {
    /// The function runs for no instance.
    #[default]
    Free,
    /// The instance is in the parameter `p0` of the frame.
    Receiver,
    /// It runs for an instance the frame does not keep.
    Unavailable,
}

/// One range of emitted text and the site that produced it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Span {
    pub file: u32,
    /// UTF-8 byte offsets into the emitted file: from `start` up to `end`,
    /// which is not part of it.
    pub start: u32,
    pub end: u32,
    pub site: SiteId,
    pub role: ReceiverRole,
    /// Whether execution can be stopped here.
    pub stop: bool,
    /// Which emission of its statement this is, within its file.
    pub occurrence: u32,
}

/// The map of one generated artifact. It belongs to the exact bytes it was
/// made with and is never applied to any other text.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Map {
    pub sites: Sites,
    pub spans: Vec<Span>,
    /// What a debugger can read in each function body.
    pub readable: Vec<crate::readable::Readable>,
    /// Which line continues each wait.
    pub continued: Vec<Continued>,
    /// The classes of the program, by the number a Debug build says an
    /// instance is of.
    pub classes: Vec<crate::readable::Instanced>,
    /// The class of each function, by the number a Debug build counts its cost
    /// under: the place among `classes` of the one an instance that runs it is
    /// of, and none for a function of no instance.
    pub owners: Vec<Option<u32>>,
}

/// The line that arms a wait, and the first and last line of what continues it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Continued {
    pub wait: Span,
    pub resume: Span,
    pub end: Span,
}

pub type Site = (SiteId, Origin);

/// An index as the `u32` the tables are keyed by. A table cannot grow past it:
/// the compiler refuses programs that large before they get here.
pub(crate) fn number(index: usize) -> u32 {
    let Ok(number) = u32::try_from(index) else {
        return u32::MAX;
    };
    number
}

impl Map {
    /// The origin of a site by the number generated code reports.
    pub fn origin(&self, site: u32) -> Option<&Origin> {
        self.sites.get(SiteId(site))
    }

    /// The site of the narrowest span of `file` that holds byte `offset`.
    pub fn at(&self, file: u32, offset: u32) -> Option<SiteId> {
        let holding = self
            .spans
            .iter()
            .filter(|span| span.file == file && span.start <= offset && offset < span.end);
        holding
            .min_by_key(|span| span.end - span.start)
            .map(|span| span.site)
    }
}
