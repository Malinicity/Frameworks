//! Starting the real engine on a project that holds a generated library.

use crate::support::Made;
use std::path::PathBuf;

pub fn godot() -> Made<PathBuf> {
    let configured = std::env::var_os("GDRUST_GODOT_BIN").ok_or("GDRUST_GODOT_BIN is not set")?;
    Ok(PathBuf::from(configured))
}

#[path = "clear.rs"]
mod reuse;
pub use reuse::clear;
