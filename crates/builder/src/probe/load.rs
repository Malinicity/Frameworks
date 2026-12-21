//! Loading a library in a real engine before it is trusted: a scratch project
//! of this program's own, a fixed checking script and the contract as data.
//! Nothing here is generated from the graph and none of it is distributed.

use crate::development::{self, Operation};
use crate::environment::Engine;
use crate::install::{EXT, OWNED, RESOURCE, extension_text};
use crate::paths;
use crate::run::{capture, tail};
use crate::store::StoreError;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

/// How long the engine may take to load and answer.
const PATIENCE: Duration = Duration::from_secs(120);

fn lay_out(scratch: &Path, name: &str, library: &[u8], rows: &str) -> Result<(), StoreError> {
    let owned = paths::descend(scratch, OWNED)?;
    let version = paths::descend(&owned, "probe")?;
    development::lay_out(scratch, &[RESOURCE])?;
    paths::new_file(&owned.join(EXT), extension_text("probe", name).as_bytes())?;
    paths::new_file(&version.join(name), library)?;
    paths::new_file(&scratch.join("expected.tsv"), rows.as_bytes())?;
    Ok(())
}

fn run(scratch: &Path, engine: &Engine, rows: &str, cancel: &AtomicBool) -> Result<(), StoreError> {
    let mut command = Command::new(&engine.path);
    command.args(development::arguments(scratch, Operation::Contract));
    let answer = capture(command, cancel, PATIENCE)?;
    let said = [answer.stdout.as_str(), "\n", &answer.stderr].concat();
    let receipt = paths::read(&scratch.join("receipt.txt"), 64)?;
    let counted = [&rows.lines().count().to_string(), "\n"].concat();
    let proven = receipt
        .and_then(|bytes| String::from_utf8(bytes).ok())
        .is_some_and(|text| text.replace("\r\n", "\n") == counted);
    let failed = said.lines().any(|line| {
        let line = line.trim_start();
        line.starts_with("ERROR:")
    });
    if !answer.success || !proven || failed {
        return Err(StoreError::Rejected(tail(&said)));
    }
    Ok(())
}

/// Load a copy of `library` in `engine` and check that it registers `rows`.
/// The game of a project that only has tools registers nothing: then it only has
/// to load.
/// The scratch project is made under `root`, which this program owns, and
/// removed afterwards.
pub(crate) fn verify(
    root: &Path,
    library: &Path,
    sum: (u64, u64),
    engine: &Engine,
    rows: &str,
    cancel: &AtomicBool,
) -> Result<(), StoreError> {
    let name = library
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(StoreError::Refused("a library without a name"))?;
    let bytes = fs::read(library)?;
    let mut hash = compiler::Fnv::new();
    hash.feed(&bytes);
    if (bytes.len() as u64, hash.finish()) != sum {
        return Err(StoreError::Refused(
            "the library changed while it was checked",
        ));
    }
    let scratch = paths::sibling(&root.join("probe"))?;
    fs::create_dir(&scratch)?;
    let outcome =
        lay_out(&scratch, name, &bytes, rows).and_then(|()| run(&scratch, engine, rows, cancel));
    let removed = fs::remove_dir_all(&scratch);
    outcome?;
    Ok(removed?)
}

#[cfg(test)]
mod tests;
