//! A media file from outside the project: checked, put in place and imported.
//! When the engine cannot import it, nothing of it stays. A video is only
//! checked and put in place: the engine plays its file as it is.

use super::import::import;
use super::import_options::{ImportRecord, forget, import_record};
use crate::install::OWNED;
use crate::{installed_by_others, paths};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// The media a project takes as one file: what the engine imports, and `ogv`,
/// which it plays as it is. A format that reads other files (`gltf`, `obj`,
/// `dae`, `fbx`, a bitmap `fnt`) is not brought in: what it names would stay
/// outside the project.
pub const MEDIA: [&str; 18] = [
    "png", "jpg", "jpeg", "webp", "svg", "bmp", "tga", "exr", "hdr", "wav", "ogg", "mp3", "glb",
    "ttf", "otf", "woff", "woff2", VIDEO,
];

pub(super) const VIDEO: &str = "ogv";

/// How far into an Ogg file its first headers are looked for: each stream opens
/// with one page, ahead of any of its content.
const OPENING: usize = 64 << 10;

/// The largest file brought in.
pub const LARGEST_MEDIA: u64 = 256 << 20;

/// The largest `.import` record that is kept to be put back.
const LARGEST_RECORD: u64 = 1 << 20;

/// What bringing one file would write.
#[derive(Debug)]
pub struct Arrival {
    root: PathBuf,
    /// The destination, from `res://`.
    relative: String,
    path: PathBuf,
    bytes: Vec<u8>,
    held: Option<Vec<u8>>,
}

impl Arrival {
    /// The bytes that would be written.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// The bytes of the file it would replace.
    pub fn held(&self) -> Option<&[u8]> {
        self.held.as_deref()
    }
}

fn refused(why: &[&str]) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, why.concat())
}

fn ending(path: &str) -> String {
    let ending = path.rsplit_once('.').map_or("", |(_, ending)| ending);
    ending.to_ascii_lowercase()
}

/// Whether `bytes` start as a file of the ending `kind` does. The engine takes
/// some files that are not what their name says: text as a `.wav` becomes an
/// empty sound without a word.
fn is_of(kind: &str, bytes: &[u8]) -> bool {
    let starts = |mark: &[u8]| bytes.starts_with(mark);
    let riff = |form: &[u8]| starts(b"RIFF") && bytes.get(8..12) == Some(form);
    // A sound in an Ogg file starts as a video does: the Theora header tells them apart.
    let theora = || {
        let opening = bytes.chunks(OPENING).next();
        opening.is_some_and(|held| held.windows(7).any(|held| held == b"\x80theora"))
    };
    match kind {
        "png" => starts(b"\x89PNG\r\n\x1a\n"),
        "jpg" | "jpeg" => starts(b"\xff\xd8\xff"),
        "webp" => riff(b"WEBP"),
        "wav" => riff(b"WAVE"),
        "bmp" => starts(b"BM"),
        "exr" => starts(b"\x76\x2f\x31\x01"),
        "hdr" => starts(b"#?RADIANCE") || starts(b"#?RGBE"),
        "ogg" => starts(b"OggS"),
        VIDEO => starts(b"OggS") && theora(),
        "mp3" => starts(b"ID3") || matches!(bytes, [0xff, next, ..] if next & 0xe0 == 0xe0),
        "glb" => starts(b"glTF"),
        "ttf" | "otf" => starts(b"\0\x01\0\0") || starts(b"OTTO") || starts(b"true"),
        "woff" => starts(b"wOFF"),
        "woff2" => starts(b"wOF2"),
        // `svg` and `tga` have no mark at their start.
        _ => true,
    }
}

/// Where in the project `asked` is, when edits may write there.
fn destination(root: &Path, asked: &str) -> io::Result<(String, PathBuf)> {
    let Some(relative) = asked.strip_prefix("res://") else {
        return Err(refused(&[asked, " is not a res:// path"]));
    };
    let path = paths::contained(root, relative)
        .map_err(|error| refused(&[asked, ": ", &error.to_string()]))?;
    let hidden = Path::new(relative).components().any(|part| {
        let Component::Normal(name) = part else {
            return false;
        };
        let name = name.to_str();
        name.is_none_or(|name| name.starts_with('.') || name.eq_ignore_ascii_case(OWNED))
    });
    if hidden || installed_by_others(Path::new(relative)) {
        return Err(refused(&[asked, " is in a folder that edits leave alone"]));
    }
    Ok((relative.to_owned(), path))
}

fn source_bytes(source: &Path) -> io::Result<Vec<u8>> {
    let shown = source.to_string_lossy();
    if !source.is_absolute() {
        return Err(refused(&[&shown, " is not a whole disk path"]));
    }
    let large = || refused(&[&shown, " is larger than 256 MiB"]);
    let read = |error| paths::told(error, "read", &[source]);
    let file = File::open(source).map_err(read)?;
    let held = file.metadata().map_err(read)?;
    if !held.is_file() {
        return Err(refused(&[&shown, " is not a file"]));
    }
    if held.len() > LARGEST_MEDIA {
        return Err(large());
    }
    let mut bytes = Vec::new();
    let mut within = file.take(LARGEST_MEDIA + 1);
    within.read_to_end(&mut bytes).map_err(read)?;
    if bytes.len() as u64 > LARGEST_MEDIA {
        return Err(large());
    }
    Ok(bytes)
}

/// What bringing `source`, a whole disk path, into the project in `root` as
/// `asked` (`res://…`) would write. Nothing is written.
pub fn arrival(root: &Path, source: &Path, asked: &str) -> io::Result<Arrival> {
    let (relative, path) = destination(root, asked)?;
    let kind = ending(&source.to_string_lossy());
    if !MEDIA.contains(&kind.as_str()) {
        let media = MEDIA.join(", ");
        return Err(refused(&["Frameworks brings in ", &media, " files"]));
    }
    if ending(&relative) != kind {
        return Err(refused(&[
            asked,
            " must end in .",
            &kind,
            " as the file does",
        ]));
    }
    let bytes = source_bytes(source)?;
    if !is_of(&kind, &bytes) {
        let shown = source.to_string_lossy();
        return Err(refused(&[&shown, " is not a ", &kind, " file"]));
    }
    let held = paths::read(&path, LARGEST_MEDIA)?;
    if held.is_some() && fs::canonicalize(source)? == fs::canonicalize(&path)? {
        return Err(refused(&[asked, " is that file already"]));
    }
    Ok(Arrival {
        root: root.to_path_buf(),
        relative,
        path,
        bytes,
        held,
    })
}

fn record_beside(path: &Path) -> PathBuf {
    let mut record = path.as_os_str().to_owned();
    record.push(".import");
    PathBuf::from(record)
}

/// Make the folders of `relative` that are not there, which are answered.
fn folders(root: &Path, relative: &str) -> io::Result<Vec<PathBuf>> {
    let mut made = Vec::new();
    let mut held = root.to_path_buf();
    let parent = relative
        .rsplit_once(['/', '\\'])
        .map_or("", |(parent, _)| parent);
    for name in parent.split(['/', '\\']).filter(|name| !name.is_empty()) {
        let there = held.join(name);
        if !paths::present(&there)? {
            made.push(there);
        }
        held = paths::descend(&held, name)?;
    }
    Ok(made)
}

/// Put the file in the project and have `engine` import it, as the engine's
/// editor does with one that appears in its folder, answering the record it
/// made: none for a video. A failure puts back what was there.
pub fn bring(
    engine: &Path,
    arrival: &Arrival,
    cancel: &AtomicBool,
) -> io::Result<Option<ImportRecord>> {
    if cancel.load(Ordering::Acquire) {
        let why = "The file was not brought in: stopped";
        return Err(io::Error::new(io::ErrorKind::Interrupted, why));
    }
    let root = arrival.root.as_path();
    let scratch = paths::descend(root, ".godot")?;
    let record = record_beside(&arrival.path);
    let recorded = paths::read(&record, LARGEST_RECORD)?;
    let made = folders(root, &arrival.relative)?;
    let before = arrival.held.as_deref();
    let done =
        paths::replace(&arrival.path, &scratch, before, Some(&arrival.bytes)).and_then(|()| {
            if ending(&arrival.relative) == VIDEO {
                return Ok(None);
            }
            // The engine imports a source again once what it made of it is gone.
            recorded
                .as_deref()
                .map_or(Ok(()), |held| forget(root, held))?;
            import(engine, root, cancel)?;
            let asked = ["res://", &arrival.relative].concat();
            let held = import_record(root, &asked)?;
            let lost = || io::Error::other([&asked, " was not imported"].concat());
            held.map(Some).ok_or_else(lost)
        });
    done.or_else(|why| {
        put_back(arrival, &scratch, recorded.as_deref(), &made).map_err(|error| {
            let both = [&why.to_string(), "; and it could not be put back: "].concat();
            io::Error::other([both, error.to_string()].concat())
        })?;
        Err(why)
    })
}

/// Only what was written for `arrival` is taken away.
fn put_back(
    arrival: &Arrival,
    scratch: &Path,
    recorded: Option<&[u8]>,
    made: &[PathBuf],
) -> io::Result<()> {
    let root = arrival.root.as_path();
    let record = record_beside(&arrival.path);
    let now = paths::read(&record, LARGEST_RECORD)?;
    if let Some(now) = &now {
        forget(root, now)?;
    }
    if now.as_deref() != recorded {
        paths::replace(&record, scratch, now.as_deref(), recorded)?;
    }
    if paths::read(&arrival.path, LARGEST_MEDIA)?.as_deref() == Some(arrival.bytes.as_slice()) {
        let written = Some(arrival.bytes.as_slice());
        paths::replace(&arrival.path, scratch, written, arrival.held.as_deref())?;
    }
    for folder in made.iter().rev() {
        // Left when something else was put in it meanwhile.
        if fs::read_dir(folder)?.next().is_none() {
            fs::remove_dir(folder)?;
        }
    }
    Ok(())
}
