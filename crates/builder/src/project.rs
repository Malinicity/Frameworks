//! The engine project a library is for: its scenes, resources and settings,
//! read as data and changed only where a name of the library changed.

mod adopt;
mod application;
mod display;
mod files;
mod import;
mod import_defaults;
mod import_options;
mod imported;
mod ingest;
mod input;
mod layers;
mod limits;
mod lines;
mod migrate;
mod model_files;
mod scenes;
mod settings;
#[cfg(test)]
mod tests;
mod text;
mod write;

pub use adopt::{
    AdoptError, AdoptionReport, Autoload, DeclaredVersion, Layer, Problem, ScriptLink, ScriptUse,
};
pub use application::{
    APPLICATION_IMAGES, BOOT_IMAGE, ICON_IMAGE, application_images, with_application_images,
};
pub use display::{display_settings, with_display};
pub use files::{IGNORED, is_skipped, project_files};
pub(crate) use import::unimported;
pub use import::{import, import_due, import_mark, never_imported};
pub(crate) use import_defaults::embed_by_default;
pub use import_options::{
    ImportOption, ImportRecord, import_record, record_options, reimport, with_import_options,
};
pub use imported::{imported, videos};
pub use ingest::{Arrival, LARGEST_MEDIA, MEDIA, arrival, bring};
pub use input::{
    Binding, DEADZONE, InputAction, InputEvent, Modifiers, Writer, action_name, input_actions,
    joy_axes, joy_buttons, key_code, key_name, mouse_buttons, with_input,
};
pub use layers::{LayerChange, LayerKind, LayerNames, layer_names, with_layer_names};
pub(crate) use limits::limited;
pub use limits::{
    WORLD_LIMITS_SECTION, with_world_limits, world_limit_key, world_limit_value, world_limits,
    world_memory,
};
pub use lines::{DIALOGUE_LINES, retire_dialogue_lines};
pub use migrate::{Edit, Migration, Use, migration};
pub use model_files::record_to_change;
pub(crate) use model_files::{named, recorded_pictures};
pub use scenes::{Asset, Held, LARGEST_SCENE, Origin, SceneNode, Scenes, is_scene};
pub use settings::{Preset, actions, presets, summary};
pub use text::quoted;
pub(crate) use text::{Entry, Section, Span, Text, dependencies, library, listed, unquoted};
pub use write::{Setting, setting, write_settings};
