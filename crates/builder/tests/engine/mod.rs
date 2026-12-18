//! What every test that compiles the corpus shares.

use crate::corpus;
use crate::support::Made;
use compiler::{Generated, Input, compile};
use std::path::{Path, PathBuf};

pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub fn generated() -> Made<Generated> {
    let authoring = corpus::document()?;
    let input = Input::capture(&authoring, |_| None)?;
    Ok(compile(&input)?)
}
