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
    /// A macro that writes what is inside it, unseen by the attributes around.
    Bridge,
}

const BRIDGE: &str = "\nmacro_rules! bridge {
    ($($inside:tt)*) => { $($inside)* };
}
";

#[derive(Default)]
pub(super) struct Imports {
    needs: BTreeSet<Need>,
    /// Classes of the engine written by their bare name.
    engine: BTreeSet<String>,
}

impl Imports {
    pub fn require(&mut self, need: Need) {
        self.needs.insert(need);
    }

    /// Name `class` of the engine without its path.
    pub fn engine(&mut self, class: &str) {
        self.engine.insert(String::from(class));
    }

    pub fn prefix(&self) -> String {
        let mut lines = String::new();
        for need in &self.needs {
            lines.push_str(match need {
                Need::Godot => "use godot::prelude::*;\n",
                Need::Support => "use crate::support;\n",
                Need::Functions => "use crate::functions;\n",
                Need::Collections => "use crate::collections;\n",
                Need::Bridge => "",
            });
        }
        for class in &self.engine {
            lines.push_str(&["use godot::classes::", class, ";\n"].concat());
        }
        if self.needs.contains(&Need::Bridge) {
            lines.push_str(BRIDGE);
        }
        lines
    }
}
