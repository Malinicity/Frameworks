//! The tools of a build, as the application offers them, and the folder that earlier versions
//! kept in a project for them. Nothing of the tools is put in a project any more: they run in a
//! temporary one, so what remains here is the list, and the removal of what an older version made.

use crate::paths;
use compiler::{BoundaryType, Export, Generated};
use std::fs;
use std::io;
use std::path::Path;

const OWNED: &str = "frameworks_tools";
const OWNER: &[u8] = b"Frameworks editor tools v1\n";
const LIMIT: u64 = 1 << 20;

/// The functions of `generated` its user can run: those that are static, take nothing and give
/// nothing, as class and function. What the library itself adds for the application is not among
/// them whatever its signature, and the order is the one of the library, without repeats.
pub fn offered_tools(generated: &Generated) -> Vec<(String, String)> {
    const INTERNAL: [&str; 4] = [
        "fault_kind",
        "fault_site",
        "take_plan",
        "frameworks_bind_selection",
    ];
    let mut found: Vec<(String, String)> = Vec::new();
    for export in &generated.api {
        if let Export::Method {
            class,
            name,
            args,
            result: BoundaryType::Unit,
            is_static: true,
        } = export
            && args.is_empty()
            && !INTERNAL.contains(&name.as_str())
            && !found
                .iter()
                .any(|(held, function)| held == class && function == name)
        {
            found.push((class.clone(), name.clone()));
        }
    }
    found
}

/// Whether `project` holds the folder an older version made for its tools, and Frameworks made it.
pub fn has_legacy_tools(project: &Path) -> io::Result<bool> {
    let owned = project.join(OWNED);
    if !paths::present(&owned)? {
        return Ok(false);
    }
    paths::ordinary(&owned, true)?;
    if paths::read(&owned.join("owner"), LIMIT)?.as_deref() != Some(OWNER) {
        return Err(io::Error::other(
            "frameworks_tools was not made by Frameworks",
        ));
    }
    Ok(true)
}

/// Remove what an older version made for the tools, when it is recognized as its own.
pub fn remove_legacy_tools(project: &Path) -> io::Result<()> {
    if has_legacy_tools(project)? {
        fs::remove_dir_all(project.join(OWNED))?;
    }
    Ok(())
}
