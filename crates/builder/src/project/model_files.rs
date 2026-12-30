//! What a model reads and what was made of it: the files its glTF names, the pictures its import
//! recorded, and what a first import of it will say.

use super::import::import;
use super::import_options::{ImportRecord, import_record, record_of, with_import_options};
use crate::json::{self, Json};
use crate::paths;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::AtomicBool;

/// Godot's record of what each file of the project depends on, as its editor writes it.
const DEPENDENCIES: [&str; 3] = [".godot", "editor", "filesystem_cache10"];
/// The largest such record, and the largest model, that is read.
const LARGEST: u64 = 1 << 30;
/// What an extracted picture can be.
const PICTURES: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

/// The pictures the import of `model`, as `a/b`, recorded that what it made depends on. A name
/// tells nothing of whose a picture is: the record does.
pub(crate) fn recorded_pictures(project: &Path, model: &str) -> io::Result<Vec<String>> {
    let cache = DEPENDENCIES
        .iter()
        .fold(project.to_path_buf(), |held, part| held.join(part));
    let Some(bytes) = paths::read(&cache, LARGEST)? else {
        return Ok(Vec::new());
    };
    let text = String::from_utf8_lossy(&bytes);
    let (folder, file) = model.split_at(model.rfind('/').map_or(0, |at| at + 1));
    let header = ["::res://", folder, "::"].concat();
    let listed = [file, "::"].concat();
    let under = text.lines().skip_while(|line| !line.starts_with(&header));
    let entry = under
        .skip(1)
        .take_while(|line| !line.starts_with("::"))
        .find(|line| line.starts_with(&listed));
    let held = entry.into_iter().flat_map(|line| line.split("<>"));
    let held = held.filter_map(|piece| piece.rsplit("::").next()?.strip_prefix("res://"));
    let pictures = held.filter(|path| {
        let ending = path.rsplit_once('.').map(|(_, ending)| ending);
        !path.starts_with(".godot/") && ending.is_some_and(|held| PICTURES.contains(&held))
    });
    Ok(pictures.map(str::to_owned).collect())
}

/// The paths a glTF names in its `list`, of a `.gltf` or of the first part of a `.glb`.
pub(crate) fn named(bytes: &[u8], list: &str) -> Vec<String> {
    let text = match bytes.strip_prefix(b"glTF") {
        Some(_) => bytes
            .get(12..16)
            .and_then(|held| held.try_into().ok())
            .map(u32::from_le_bytes)
            .and_then(|size| usize::try_from(size).ok())
            .and_then(|size| bytes.get(20..)?.get(..size)),
        None => Some(bytes),
    };
    let held = text.and_then(|held| std::str::from_utf8(held).ok());
    let held = held.and_then(|held| json::parse(held.trim_end()));
    let listed = held.as_ref().and_then(|held| held.get(list));
    listed
        .map_or(&[][..], Json::list)
        .iter()
        .filter_map(|entry| entry.get("uri")?.text())
        .filter(|uri| !uri.starts_with("data:"))
        .map(decoded)
        .collect()
}

/// `uri` with its `%XX` read back.
fn decoded(uri: &str) -> String {
    let mut parts = uri.split('%');
    let mut out = parts
        .next()
        .map_or(Vec::new(), |held| held.as_bytes().to_vec());
    for part in parts {
        let read = part
            .get(..2)
            .and_then(|held| u8::from_str_radix(held, 16).ok());
        match read {
            Some(byte) => {
                out.push(byte);
                out.extend(part.bytes().skip(2));
            }
            None => {
                out.push(b'%');
                out.extend(part.bytes());
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The record of `asked`, a file never imported, to make `changes` of: the project is imported
/// only when they can be made, so that a refusal leaves it as it was.
pub fn record_to_change(
    engine: &Path,
    root: &Path,
    asked: &str,
    changes: &[(String, Json)],
    cancel: &AtomicBool,
) -> io::Result<Option<ImportRecord>> {
    let first = first_import_record(engine, root, asked, cancel)?;
    with_import_options(&first, changes)?;
    import(engine, root, cancel)?;
    import_record(root, asked)
}

/// What the first import of `asked` will say of it, learnt by importing a copy in a folder of the
/// cache.
fn first_import_record(
    engine: &Path,
    root: &Path,
    asked: &str,
    cancel: &AtomicBool,
) -> io::Result<ImportRecord> {
    let (file, _) = record_of(root, asked)?;
    let trial = paths::descend(root, ".godot")?.join("frameworks-first-import");
    if trial.try_exists()? {
        fs::remove_dir_all(&trial)?;
    }
    fs::create_dir(&trial)?;
    let learnt = learn(engine, &file, &trial, cancel);
    fs::remove_dir_all(&trial)?;
    learnt
}

fn learn(
    engine: &Path,
    file: &Path,
    trial: &Path,
    cancel: &AtomicBool,
) -> io::Result<ImportRecord> {
    let unnamed = || io::Error::new(io::ErrorKind::InvalidInput, "The file has no name");
    let name = file.file_name().and_then(|held| held.to_str());
    let name = name.ok_or_else(unnamed)?;
    fs::write(trial.join("project.godot"), "config_version=5\n")?;
    fs::copy(file, trial.join(name))?;
    let bytes = paths::read(file, LARGEST)?;
    let bytes = bytes.ok_or_else(|| io::Error::other("the file is gone"))?;
    let folder = file.parent().ok_or_else(unnamed)?;
    for list in ["buffers", "images"] {
        for uri in named(&bytes, list) {
            // Only what is beside the model or under it goes into the copy.
            let under = Path::new(&uri);
            let inside = under
                .components()
                .all(|part| matches!(part, std::path::Component::Normal(_)));
            if !inside || !folder.join(under).is_file() {
                continue;
            }
            let copy = trial.join(under);
            if let Some(held) = copy.parent() {
                fs::create_dir_all(held)?;
            }
            fs::copy(folder.join(under), copy)?;
        }
    }
    import(engine, trial, cancel)?;
    let record = import_record(trial, name)?;
    record.ok_or_else(|| {
        let why = "Godot does not import a file of this kind";
        io::Error::new(io::ErrorKind::InvalidInput, why)
    })
}
