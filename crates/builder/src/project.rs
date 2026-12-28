//! The engine project a library is for: its scenes, resources and settings,
//! read as data and changed only where a name of the library changed.

mod adopt;
mod files;
mod import;
mod imported;
mod input;
mod limits;
mod lines;
mod migrate;
mod scenes;
mod settings;
mod table;
#[cfg(test)]
mod tests;
mod text;
mod write;

pub use adopt::{
    AdoptError, AdoptionReport, Autoload, DeclaredVersion, Layer, Problem, ScriptLink, ScriptUse,
};
pub use files::{IGNORED, is_skipped, project_files};
pub(crate) use import::SOURCES;
pub use import::{import, import_due, import_mark, never_imported};
pub use imported::imported;
pub use input::{
    Binding, DEADZONE, InputAction, InputEvent, Modifiers, Writer, action_name, input_actions,
    joy_axes, joy_buttons, key_code, key_name, mouse_buttons, with_input,
};
pub(crate) use limits::limited;
pub use limits::{
    WORLD_LIMITS_SECTION, with_world_limits, world_limit_key, world_limit_value, world_limits,
    world_memory,
};
pub use lines::{DIALOGUE_LINES, write_dialogue_lines};
pub use migrate::{Edit, Migration, Use, migration};
pub use scenes::{Asset, Held, Origin, SceneNode, Scenes, is_scene};
pub use settings::{Preset, actions, presets, summary};
pub use text::quoted;
pub(crate) use text::{Entry, Section, Span, Text, dependencies, library, listed, unquoted};
pub use write::{Setting, setting, write_settings};
