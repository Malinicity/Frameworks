//! What every test that compiles the corpus shares.

use crate::corpus;
use crate::support::Made;
use compiler::{Generated, Input, compile};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The corpus compiled, once in a test process.
pub fn generated() -> Made<Generated> {
    static HELD: OnceLock<Result<Generated, String>> = OnceLock::new();
    let held = HELD.get_or_init(|| compiled().map_err(|error| error.to_string()));
    Ok(held.clone()?)
}

fn compiled() -> Made<Generated> {
    let authoring = corpus::document()?;
    let input = Input::capture(&authoring, |_| None)?;
    Ok(compile(&input)?)
}
