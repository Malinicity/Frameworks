//! The `use` lines a generated module needs, and no others.
//!
//! The module is written first; its imports are then chosen from what its
//! text mentions, so none is ever unused and none is missing.

/// Names the engine prelude brings that generated code writes or calls.
pub(super) const PRELUDE: [&str; 12] = [
    "GodotClass",
    "godot_api",
    "Gd",
    "GString",
    "Base",
    "Node",
    "Variant",
    "VarArray",
    "to_variant",
    "emit_signal",
    "is_instance_valid",
    "Object",
];

/// Whether `word` stands in `text` as a whole identifier.
fn mentions(text: &str, word: &str) -> bool {
    let part = |character: char| character.is_ascii_alphanumeric() || character == '_';
    text.match_indices(word).any(|(start, found)| {
        let before = text[..start].chars().next_back();
        let after = text[start + found.len()..].chars().next();
        !before.is_some_and(part) && !after.is_some_and(part)
    })
}

pub(super) struct Imports<'t> {
    body: &'t str,
    /// Per module path, the items that are used.
    found: Vec<(String, Vec<String>)>,
}

impl<'t> Imports<'t> {
    pub const fn new(body: &'t str) -> Self {
        Self {
            body,
            found: Vec::new(),
        }
    }

    /// Import `item` of `path` when the body mentions any of `triggers`.
    pub fn when<S: AsRef<str>>(
        mut self,
        path: &str,
        item: &str,
        triggers: impl IntoIterator<Item = S>,
    ) -> Self {
        if !triggers
            .into_iter()
            .any(|word| mentions(self.body, word.as_ref()))
        {
            return self;
        }
        match self.found.iter_mut().find(|(known, _)| known == path) {
            Some((_, items)) => items.push(String::from(item)),
            None => self
                .found
                .push((String::from(path), vec![String::from(item)])),
        }
        self
    }

    /// Import `item` of `path` when the body mentions it by that name.
    pub fn name(self, path: &str, item: &str) -> Self {
        self.when(path, item, [item])
    }

    /// Import the module `path` itself when the body mentions it.
    pub fn module(self, path: &str) -> Self {
        let (parent, last) = match path.rsplit_once("::") {
            Some(found) => found,
            None => ("", path),
        };
        self.when(parent, last, [last])
    }

    pub fn text(self) -> String {
        let mut out = String::new();
        for (path, items) in &self.found {
            let line = match items.as_slice() {
                [only] => ["use ", path, "::", only, ";"].concat(),
                many => ["use ", path, "::{", &many.join(", "), "};"].concat(),
            };
            out.push_str(&line);
            out.push('\n');
        }
        out
    }
}
