//! Where generated code comes from.
//!
//! Every statement the compiler emits carries a [`SiteId`]: an index into a
//! table of [`Origin`]s that names the document, graph and node that produced
//! it, through every macro use that expanded it. Code that stands for no node
//! says what it stands for instead of borrowing a node's identity.

use visual::document::{DocumentId, GraphId};
use visual::graph::{NodeId, SymbolId};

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

#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Origin {
    /// A node, reached through the macro uses in `through`, outermost first.
    Node {
        document: u128,
        graph: GraphId,
        node: NodeId,
        through: Box<[Use]>,
    },
    /// A declaration: a function signature, a structure, a class.
    Declaration { document: u128, symbol: SymbolId },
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
}

/// The deduplicated origins of one compilation. Sites are numbered in the
/// order they are first asked for, which follows the program and not the
/// layout of the graph.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Sites {
    origins: Vec<Origin>,
}

impl Sites {
    pub fn intern(&mut self, origin: Origin) -> SiteId {
        let found = self.origins.iter().position(|known| *known == origin);
        let index = match found {
            Some(index) => index,
            None => {
                self.origins.push(origin);
                self.origins.len() - 1
            }
        };
        SiteId(number(index))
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

/// One range of emitted text and the site that produced it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Span {
    pub file: u32,
    /// UTF-8 byte offsets into the emitted file.
    pub start: u32,
    pub end: u32,
    pub site: SiteId,
}

/// The map of one generated artifact. It belongs to the exact bytes it was
/// made with and is never applied to any other text.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Map {
    pub sites: Sites,
    pub spans: Vec<Span>,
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
        self.sites
            .iter()
            .find(|(id, _)| id.number() == site)
            .map(|(_, origin)| origin)
    }

    /// The site of the narrowest span of `file` that holds byte `offset`.
    pub fn at(&self, file: u32, offset: u32) -> Option<SiteId> {
        let holding = self
            .spans
            .iter()
            .filter(|span| span.file == file && span.start <= offset && offset <= span.end);
        holding
            .min_by_key(|span| span.end - span.start)
            .map(|span| span.site)
    }
}
