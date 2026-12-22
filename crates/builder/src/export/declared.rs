//! The libraries a project declares for itself. A game without documents is
//! one written by hand: its export is proven by holding, for the mode asked,
//! each of those libraries as the author built it.

use super::{ExportError, refused};
use crate::project::{Text, project_files};
use crate::store::Profile;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

/// A library of the author, as it was when the export began.
pub(super) struct Declared {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Whether the engine asks an exported Windows x86_64 game of `profile` for `tag`.
fn asked(tag: &str, profile: Profile) -> bool {
    let (mode, template) = match profile {
        Profile::Debug => ("debug", "template_debug"),
        Profile::Release => ("release", "template_release"),
    };
    [
        "windows", "x86_64", "pc", "single", "template", mode, template,
    ]
    .contains(&tag)
}

/// The file a descriptor names for that game: as the engine chooses, the first
/// of the entries with the most tags among those whose tags it all has.
fn chosen(text: &Text, profile: Profile) -> Option<&str> {
    let section = text.section("libraries")?;
    let mut best: Option<(usize, &str)> = None;
    for entry in &section.entries {
        let tags = text.at(&entry.key).trim().split('.');
        let count = tags.clone().count();
        let ours = tags.into_iter().all(|tag| asked(tag, profile));
        if ours && best.is_none_or(|(held, _)| count > held) {
            best = Some((count, text.at(&entry.value).trim().trim_matches('"')));
        }
    }
    best.map(|(_, place)| place)
}

fn resolved(project: &Path, descriptor: &Path, place: &str) -> PathBuf {
    match place.strip_prefix("res://") {
        Some(inside) => project.join(inside),
        None => descriptor
            .parent()
            .map_or_else(|| PathBuf::from(place), |folder| folder.join(place)),
    }
}

/// The libraries the project declares for a game of `profile`; none when it
/// declares none.
pub(super) fn libraries(
    project: &Path,
    profile: Profile,
    cancel: &AtomicBool,
) -> Result<Vec<Declared>, ExportError> {
    let mut found = Vec::new();
    for descriptor in project_files(project, &["gdextension"], cancel)? {
        let shown = descriptor.to_string_lossy();
        let text = Text::read(fs::read_to_string(&descriptor)?)
            .map_err(|_| refused(&["Cannot read the extension descriptor ", &shown]))?;
        let Some(place) = chosen(&text, profile) else {
            continue;
        };
        let path = resolved(project, &descriptor, place);
        let name = path.file_name().and_then(|name| name.to_str());
        let name = name.ok_or_else(|| refused(&[&shown, " names no library file: ", place]))?;
        let bytes = fs::read(&path).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => refused(&[
                "The library declared in ",
                &shown,
                " was not built: ",
                place,
            ]),
            _ => ExportError::Io(error),
        })?;
        found.push(Declared {
            name: name.to_owned(),
            bytes,
        });
    }
    Ok(found)
}

/// Whether the game in `folder` holds each of `own`, and no other file under
/// one of their names.
pub(super) fn held(folder: &Path, files: &[PathBuf], own: &[Declared]) -> Result<(), ExportError> {
    for library in own {
        let mut present = false;
        for file in files {
            let name = file.file_name().and_then(|name| name.to_str());
            if name.is_some_and(|name| name.eq_ignore_ascii_case(&library.name)) {
                present = fs::read(folder.join(file))? == library.bytes;
                if !present {
                    break;
                }
            }
        }
        if !present {
            return Err(refused(&[
                "The game does not hold the library the project declares for it, as it was built: ",
                &library.name,
            ]));
        }
    }
    Ok(())
}
