//! The engine project a library is for: its scenes, resources and settings,
//! read as data and changed only where a name of the library changed.

mod files;
mod import;
mod imported;
mod migrate;
mod scenes;
mod settings;
#[cfg(test)]
mod tests;
mod text;

pub use files::{IGNORED, is_skipped, project_files};
pub use import::{import, never_imported};
pub use imported::imported;
pub use migrate::{Edit, Migration, Use, migration};
pub use scenes::{Asset, Held, SceneNode, Scenes, is_scene};
pub use settings::{Preset, actions, presets};
pub(crate) use text::{Entry, Section, Span, Text, called, dependencies, library, unquoted};
