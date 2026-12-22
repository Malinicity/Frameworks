//! The tools of a project, which a build makes beside its game and Frameworks runs itself.

use builder::{Generation, offered_tools};
use compiler::Generated;
use std::sync::Arc;

/// What a request knows of the tools of its project.
#[derive(Clone, Debug, Default)]
pub enum Kit {
    /// It was about one document, and says nothing of the rest.
    #[default]
    Unknown,
    /// The project has none.
    None,
    Built(Box<Generation>, Arc<Generated>),
}

/// A document of tools has no game to run in.
pub(super) const ALONE: &str = "This document holds tools. Save it in the project chosen in Preferences and build: Tools > Resource Tools runs them";

impl Kit {
    /// The tools a build offers, as class and function, in a stable order.
    pub fn offered(&self) -> Vec<(String, String)> {
        match self {
            Self::Built(_, generated) => offered_tools(generated),
            Self::Unknown | Self::None => Vec::new(),
        }
    }
}
