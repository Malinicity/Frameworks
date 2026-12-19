//! What a generation is made of, and the proof that it still is.
//!
//! A generation directory holds its library, the symbols when there are any
//! and a manifest of a fixed shape: what built it and, for every file, its
//! size and digest. Anything else in the directory, or any difference, makes it
//! not a generation. The digest (FNV-1a, 64 bits) catches truncated and edited
//! files; it is not a defence against someone who rewrites a file on purpose
//! and its manifest.

use crate::environment::TARGET;
use crate::paths;
use crate::store::Profile;
use compiler::Fnv;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

pub(crate) const FILE: &str = "manifest";
/// What a staging directory carries while its publication is not finished.
pub(crate) const MARKER: &str = "staging.frameworks";
pub(crate) const STAGING: &[u8] = b"frameworks-staging 1\n";
pub(crate) const SYMBOLS: &str = "frameworks_game.pdb";
const HEADER: &str = "frameworks-generation 2";
const LIMIT: u64 = 4096;

pub(crate) fn hex(value: u64) -> String {
    let mut out = String::new();
    for shift in (0..16).rev() {
        let nibble = ((value >> (shift * 4)) & 0xf) as u32;
        out.extend(char::from_digit(nibble, 16));
    }
    out
}

/// Sixteen lowercase hexadecimal digits, as [`hex`] writes them.
pub(crate) fn digits(text: &str) -> Option<u64> {
    let value = u64::from_str_radix(text, 16).ok()?;
    (hex(value) == text).then_some(value)
}

/// A decimal number written without sign or leading zeros.
pub(crate) fn canonical(text: &str) -> Option<u64> {
    let value: u64 = text.parse().ok()?;
    (value.to_string() == text).then_some(value)
}

fn bad(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

pub(crate) fn summed(path: &Path) -> io::Result<(u64, u64)> {
    let mut file = File::open(path)?;
    let mut hash = Fnv::new();
    let mut size = 0u64;
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let read = file.read(&mut chunk)?;
        let Some(bytes) = chunk.get(..read).filter(|bytes| !bytes.is_empty()) else {
            return Ok((size, hash.finish()));
        };
        hash.feed(bytes);
        size += read as u64;
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Part {
    pub name: String,
    pub size: u64,
    pub sum: u64,
}

impl Part {
    /// The description of the file `name` of `directory`.
    pub fn of(directory: &Path, name: String) -> io::Result<Self> {
        let (size, sum) = summed(&directory.join(&name))?;
        Ok(Self { name, size, sum })
    }

    fn line(&self, role: &str) -> String {
        [
            role,
            " ",
            &self.size.to_string(),
            " ",
            &hex(self.sum),
            " ",
            &self.name,
            "\n",
        ]
        .concat()
    }
}

fn part(line: &str, role: &str, expected: &str) -> io::Result<Part> {
    let fields: Vec<_> = line.split(' ').collect();
    let [tag, len, digest, name] = fields.as_slice() else {
        return Err(bad("invalid manifest entry"));
    };
    if *tag != role || *name != expected {
        return Err(bad("unexpected artifact"));
    }
    let size = canonical(len).ok_or(bad("invalid artifact size"))?;
    let sum = digits(digest).ok_or(bad("invalid digest"))?;
    if size == 0 {
        return Err(bad("an empty artifact"));
    }
    Ok(Part {
        name: expected.to_owned(),
        size,
        sum,
    })
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Manifest {
    pub number: u64,
    pub identity: String,
    pub engine: String,
    pub api: String,
    pub profile: Profile,
    /// What it was made from, whatever the profile. A generation published
    /// before this was recorded has none.
    pub sources: Option<String>,
    pub library: Part,
    pub symbols: Option<Part>,
}

pub(crate) fn library_name(number: u64) -> String {
    ["frameworks_game_", &number.to_string(), ".dll"].concat()
}

impl Manifest {
    /// The bytes of the manifest, its checksum line last.
    pub fn text(&self) -> String {
        let mut body = [
            HEADER,
            "\nnumber ",
            &self.number.to_string(),
            "\nidentity ",
            &self.identity,
            "\nengine ",
            &self.engine,
            "\napi ",
            &self.api,
            "\nprofile ",
            self.profile.name(),
            "\ntarget ",
            TARGET,
            "\n",
        ]
        .concat();
        if let Some(sources) = &self.sources {
            body.extend(["sources ", sources, "\n"]);
        }
        body.push_str(&self.library.line("library"));
        if let Some(symbols) = &self.symbols {
            body.push_str(&symbols.line("symbols"));
        }
        let mut check = Fnv::new();
        check.feed(body.as_bytes());
        [&body, "end ", &hex(check.finish()), "\n"].concat()
    }

    /// Read the manifest of `directory`, which must describe generation
    /// `number` and be written exactly as [`Manifest::text`] writes it.
    pub fn read(directory: &Path, number: u64) -> io::Result<Self> {
        let path = directory.join(FILE);
        paths::ordinary(&path, false)?;
        let mut text = String::new();
        File::open(path)?
            .take(LIMIT + 1)
            .read_to_string(&mut text)?;
        if text.len() as u64 > LIMIT {
            return Err(bad("an oversized manifest"));
        }
        let mut lines = text.lines();
        if lines.next() != Some(HEADER) {
            return Err(bad("an unknown manifest format"));
        }
        let mut field = |name: &str| {
            lines
                .next()
                .and_then(|line| line.strip_prefix(name))
                .ok_or(bad("a missing manifest field"))
        };
        let held = canonical(field("number ")?).ok_or(bad("invalid number"))?;
        let identity = field("identity ")?.to_string();
        let engine = field("engine ")?.to_string();
        let api = field("api ")?.to_string();
        let profile = Profile::named(field("profile ")?).ok_or(bad("invalid profile"))?;
        let target = field("target ")?;
        let mut line = lines.next().ok_or(bad("no library"))?;
        let mut sources = None;
        if let Some(held) = line.strip_prefix("sources ") {
            digits(held).ok_or(bad("invalid sources"))?;
            sources = Some(held.to_string());
            line = lines.next().ok_or(bad("no library"))?;
        }
        let library = part(line, "library", &library_name(number))?;
        let symbols = match lines.next() {
            Some(line) if line.starts_with("symbols ") => Some(part(line, "symbols", SYMBOLS)?),
            _ => None,
        };
        let manifest = Self {
            number: held,
            identity,
            engine,
            api,
            profile,
            sources,
            library,
            symbols,
        };
        let canonical_digests = [&manifest.identity, &manifest.engine, &manifest.api]
            .iter()
            .all(|value| digits(value).is_some());
        let consistent = held == number
            && number > 0
            && target == TARGET
            && canonical_digests
            && (manifest.symbols.is_some() || profile == Profile::Release);
        // Writing it again must give the same bytes: order, checksum and end.
        if !consistent || manifest.text() != text {
            return Err(bad("a manifest that does not describe this generation"));
        }
        Ok(manifest)
    }

    /// The digest of the manifest itself, which an activation records.
    pub fn sum(&self) -> u64 {
        let mut hash = Fnv::new();
        hash.feed(self.text().as_bytes());
        hash.finish()
    }

    /// The directory holds exactly what the manifest lists, unchanged.
    pub fn check_files(&self, directory: &Path, staging: bool) -> io::Result<()> {
        paths::ordinary(directory, true)?;
        let parts: Vec<&Part> = std::iter::once(&self.library)
            .chain(self.symbols.as_ref())
            .collect();
        for entry in fs::read_dir(directory)? {
            let name = entry?.file_name();
            let listed = name == FILE
                || (staging && name == MARKER)
                || parts.iter().any(|held| *held.name.as_str() == name);
            if !listed {
                return Err(bad("a file the manifest does not list"));
            }
        }
        for held in parts {
            let path = directory.join(&held.name);
            paths::ordinary(&path, false)?;
            if summed(&path)? != (held.size, held.sum) {
                return Err(bad("a file that differs from its manifest"));
            }
        }
        Ok(())
    }
}
