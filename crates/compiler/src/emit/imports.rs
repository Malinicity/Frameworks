//! The `use` lines a generated module needs, and no others.
//!
//! Each writer records what it writes as it writes it, so the text of a module,
//! with the literals and names of its author in it, is never read back.

use std::collections::BTreeSet;

/// What a generated module can name without a path of its own. Everything else
/// is written with its full path.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum Need {
    Godot,
    Support,
    Functions,
    Collections,
}

#[derive(Default)]
pub(super) struct Imports(BTreeSet<Need>);

impl Imports {
    pub fn require(&mut self, need: Need) {
        self.0.insert(need);
    }

    pub fn prefix(&self) -> String {
        let mut lines = String::new();
        for need in &self.0 {
            lines.push_str(match need {
                Need::Godot => "use godot::prelude::*;\n",
                Need::Support => "use crate::support;\n",
                Need::Functions => "use crate::functions;\n",
                Need::Collections => "use crate::collections;\n",
            });
        }
        lines
    }
}
