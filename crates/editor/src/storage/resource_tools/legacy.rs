//! Taking away what earlier versions left in a project, under the same record as any other change
//! of its files: an interruption is put back by the next admission.

use super::record::{self, FileRow, Intent};
use super::{Guard, rows};
use builder::Legacy;
use std::path::Path;

/// Remove from `project` what `shown` lists, keeping copies in `backup`. Refused when the project
/// no longer holds exactly that.
pub fn remove_legacy(
    state: &Path,
    project: &Path,
    backup: &Path,
    shown: &Legacy,
) -> Result<Vec<String>, String> {
    let guard = Guard::writing(state, project)?;
    let (found, changes) = Legacy::changes(project)?;
    if found != *shown {
        return Err(String::from(
            "What the project holds changed since it was shown. Look at it again",
        ));
    }
    if changes.is_empty() {
        return builder::remove(project, backup);
    }
    let intent = Intent {
        files: changes
            .into_iter()
            .map(|(path, before, after)| FileRow {
                path,
                before,
                after,
                identity: None,
            })
            .collect(),
        moves: Vec::new(),
    };
    let dir = guard.publish(&intent).map_err(|error| error.to_string())?;
    let done = builder::remove(project, backup).and_then(|done| {
        record::commit(&dir).map_err(|error| error.to_string())?;
        Ok(done)
    });
    match done {
        Ok(done) => {
            // A cleanup that fails is tried again at the next admission.
            drop(guard.discard(&dir));
            Ok(done)
        }
        Err(why) => {
            let left = rows::put_back(project, &intent, intent.files.len());
            Err(guard.reversed(&dir, why, left))
        }
    }
}
