//! The engine project a library is for: its scenes, resources and settings,
//! read as data and changed only where a name of the library changed.

mod adopt;
mod files;
mod import;
mod imported;
mod migrate;
mod scenes;
mod settings;
#[cfg(test)]
mod tests;
mod text;

pub use adopt::{
    AdoptError, AdoptionReport, Autoload, DeclaredVersion, Layer, Problem, ScriptLink, ScriptUse,
};
pub use files::{IGNORED, is_skipped, project_files};
pub(crate) use import::SOURCES;
pub use import::{import, import_due, import_mark, never_imported};
pub use imported::imported;
pub use migrate::{Edit, Migration, Use, migration};
pub use scenes::{Asset, Held, Origin, SceneNode, Scenes, is_scene};
pub use settings::{Preset, actions, presets, summary};
pub(crate) use text::{Entry, Section, Span, Text, dependencies, library, listed, unquoted};
