//! The native side of the compiler: it takes generated source, builds it
//! with Cargo, and keeps the resulting libraries as generations that can be
//! activated, recovered and replaced without losing the last good one.
//!
//! Compiling is pure and lives in `compiler`; everything here touches the
//! disk or starts a process.

#![forbid(unsafe_code)]
#![deny(clippy::panic, clippy::indexing_slicing)]

mod catalog;
mod development;
mod environment;
mod export;
mod install;
mod json;
mod layout;
mod legacy;
mod manifest;
mod modules;
mod paths;
mod portable;
mod probe;
mod project;
mod report;
mod resource_tools;
mod run;
mod spelling;
mod store;
#[cfg(test)]
mod tests;

pub use catalog::{
    ProjectClasses, Snapshot, check_manifests, checked_classes, last_stored, last_stored_classes,
    refresh, refresh_classes, stored, stored_classes,
};
pub use development::add_development;
pub use environment::{
    CheckReport, Component, Finding, FindingKind, Purpose, Step, check, ignored_variables, prove,
    set_up, supported as supported_engine, tools_in_use,
};
pub use export::{ExportError, Order, Receipt, export_checked};
pub use install::{
    Installed, OWNED_ELSEWHERE, Project, RESOURCE, discard, has_legacy_tools, install,
    install_for_run, published, remove_legacy_tools, sandbox,
};
pub use json::{Json, parse as parse_json};
pub use layout::{
    Along, Gap, Layout, LayoutError, LayoutRefusal, Paint, PaintBox, PaintText, PreviewControl,
    PreviewFile, PreviewFont, PreviewPixels, Rgba, Screen, UNSEEN_WINDOW, ViewRect, ViewSize,
    Withheld, preview_assets, preview_layout, preview_settings,
};
pub use legacy::{Leftover, Legacy, admit, find, remove, scan};
pub use modules::{MODULES, RustModule, playtest, rust_modules};
pub use paths::{contained, identity as file_identity};
pub use project::{
    APPLICATION_IMAGES, BOOT_IMAGE, ICON_IMAGE, application_images, with_application_images,
};
pub use project::{
    AdoptError, AdoptionReport, Asset, Autoload, Binding, DEADZONE, DeclaredVersion, Edit, Held,
    IGNORED, InputAction, InputEvent, Layer, Migration, Modifiers, Origin, Preset, Problem,
    SceneNode, Scenes, ScriptLink, ScriptUse, Setting, Use, Writer, action_name, actions, import,
    import_due, import_mark, imported, input_actions, is_scene, is_skipped, joy_axes, joy_buttons,
    key_code, key_name, migration, mouse_buttons, never_imported, presets, project_files, quoted,
    retire_dialogue_lines, setting, summary, videos, with_input, write_settings,
};
pub use project::{Arrival, LARGEST_MEDIA, MEDIA, arrival, bring};
pub use project::{DIALOGUE_LINES, LARGEST_SCENE};
pub use project::{ImportOption, ImportRecord, import_record, reimport, with_import_options};
pub use project::{LayerChange, LayerKind, LayerNames, layer_names, with_layer_names};
pub use project::{
    WORLD_LIMITS_SECTION, with_world_limits, world_limit_key, world_limit_value, world_limits,
    world_memory,
};
pub use project::{display_settings, with_display};
pub use project::{record_options, record_to_change};
pub use report::{Diagnostic, Level, Located, Place, Report};
pub use resource_tools::{
    Argument, BadArgument, Call, Calls, Chosen, Clip, Collision, ComposeError, Composition, Doomed,
    Inspection, Kept, Looping, Property, PropertyValue, Proposal, RagdollBone, Referencer, Refusal,
    Removal, Replace, ReportRow, Request, Route, Row, SceneEdit, SetRow, ToolError, Track, Unused,
    Used, ValueKind, Waypoint, asset_removal, compose, expand, inspect, installed_by_others,
    preview, ready, remove_assets, route, unused_assets,
};
pub use run::{Failure, Output};
pub use spelling::spelled_as_on_disk;
pub use store::{Built, CommitGate, Generation, Profile, Recovery, Spent, Store, StoreError};
