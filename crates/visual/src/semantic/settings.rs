//! What a document states about itself as part of a project.

use crate::document::GraphId;
use crate::graph::Position;

/// The class that shows the free functions of a document that names none.
pub const LIBRARY: &str = "Functions";

/// Bookmarks one document holds, and one person keeps.
pub const MAX_MARKS: usize = 256;

/// A named place of a document, to go back to it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Mark {
    pub name: Box<str>,
    pub graph: GraphId,
    /// The node it was put on. While it exists, the mark is where it is.
    pub node: Option<usize>,
    pub at: Position,
}

#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Settings {
    /// The class that shows the functions that belong to no class.
    pub library: Option<Box<str>>,
    /// Works in the Godot editor and not in the game: it is built apart, and
    /// what it changes is undone there.
    pub tool: bool,
    /// Left out when the project is built.
    pub excluded: bool,
    /// The bookmarks everyone who opens it sees. One whose graph was deleted
    /// leads nowhere, and comes back with it.
    pub marks: Vec<Mark>,
}

impl Settings {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The name of the class that shows the functions of the document.
    pub fn library(&self) -> &str {
        match &self.library {
            Some(name) => name,
            None => LIBRARY,
        }
    }
}
