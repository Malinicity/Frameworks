//! The tools of the Godot editor, which a project builds beside its game.

use crate::studio::run::project::Game;
use builder::{Generation, install_tools, remove_tools};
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

const READY: &str = "The editor tools are built. Godot lists them under Project > Tools > Frameworks with the plugin of Tools > Connection Settings turned on";
/// A document of tools has no game to run in.
pub(super) const ALONE: &str = "This document holds tools for the Godot editor. Save it in the project chosen in Preferences and build: the tools go there";

impl Kit {
    /// Bring the tools of the project up to date with this, and what to tell
    /// its author.
    pub(super) fn install(&self, game: &Game) -> Result<Option<String>, String> {
        let Game::Own(project) = game else {
            return Ok(None);
        };
        let done = match self {
            Self::Unknown => return Ok(None),
            Self::None => remove_tools(project.dir()).map(|()| None),
            Self::Built(generation, generated) => {
                install_tools(generation, generated, project.dir()).map(|()| Some(READY.into()))
            }
        };
        done.map_err(|error| error.to_string())
    }
}
