//! What the resources of a preview project say they use, asked of the engine through the node
//! of the preview: a binary resource is never looked into here.

use super::{PreviewFile, ask};
use crate::json::Json;
use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;

const FLAG: &str = "--dependencies";
/// The most names one run is given, so that its command line is not too long.
const BATCH: usize = 200;

fn file(row: &Json) -> Option<PreviewFile> {
    let [uid, path] = row.list() else {
        return None;
    };
    Some(PreviewFile {
        uid: uid.text()?.to_owned(),
        path: path.text()?.to_owned(),
    })
}

/// The files each of `names` uses, as the engine run on the preview project at `preview` lists
/// them. A name that is only an identity is answered with its file, under that identity.
pub(super) fn dependencies(
    engine: &Path,
    preview: &Path,
    names: &[String],
    cancel: &AtomicBool,
) -> io::Result<Vec<PreviewFile>> {
    let mut found = Vec::new();
    for batch in names.chunks(BATCH) {
        let asked: Vec<String> = std::iter::once(String::from(FLAG))
            .chain(batch.iter().cloned())
            .collect();
        let told = ask(engine, preview, &asked, cancel).map_err(io::Error::other)?;
        let rows = told.answer.get("dependencies").filter(|_| told.success);
        let rows: Option<Vec<PreviewFile>> =
            rows.and_then(|rows| rows.list().iter().map(file).collect());
        found.extend(rows.ok_or_else(|| io::Error::other(told.unread()))?);
    }
    Ok(found)
}
