//! What a generation is made of, and the proof that it still is.
//!
//! A generation directory holds a manifest: the identity of the build, and
//! for every file its size and a checksum. A directory without a manifest, or
//! with a file that is missing or of another size, is not a generation. The
//! checksum (FNV-1a, 64 bits) catches truncated and edited files; it is not a
//! defence against someone who rewrites a file on purpose and its manifest.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::Path;

pub(crate) const FILE: &str = "manifest";

/// FNV-1a over bytes.
pub(crate) struct Fnv(u64);

impl Fnv {
    pub fn new() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }

    pub fn feed(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.0 ^= u64::from(*byte);
            self.0 = self.0.wrapping_mul(0x0100_0000_01b3);
        }
    }

    /// One field of a longer text: the bytes and a terminator, so that two
    /// fields cannot run into each other.
    pub fn field(&mut self, bytes: &[u8]) {
        self.feed(bytes);
        self.feed(&[0]);
    }

    pub fn finish(&self) -> u64 {
        self.0
    }
}

pub(crate) fn hex(value: u64) -> String {
    let mut out = String::new();
    for shift in (0..16).rev() {
        let nibble = ((value >> (shift * 4)) & 0xf) as u32;
        out.extend(char::from_digit(nibble, 16));
    }
    out
}

fn bad(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, reason)
}

fn summed(path: &Path) -> io::Result<(u64, u64)> {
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

/// The text of the manifest of `names`, which are files of `directory`.
pub(crate) fn describe(directory: &Path, identity: &str, names: &[String]) -> io::Result<String> {
    let mut text = ["identity ", identity, "\n"].concat();
    for name in names {
        let (size, sum) = summed(&directory.join(name))?;
        text.push_str(&["file ", &size.to_string(), " ", &hex(sum), " ", name, "\n"].concat());
    }
    Ok(text)
}

/// The identity a manifest records.
pub(crate) fn identity(directory: &Path) -> io::Result<String> {
    let text = fs::read_to_string(directory.join(FILE))?;
    let first = text.lines().next().ok_or(bad("an empty manifest"))?;
    let held = first.strip_prefix("identity ");
    Ok(held.ok_or(bad("a manifest without identity"))?.to_string())
}

/// Every file the manifest lists is there with the size it had. With `deep`
/// the checksum is compared too.
pub(crate) fn check(directory: &Path, deep: bool) -> io::Result<()> {
    let text = fs::read_to_string(directory.join(FILE))?;
    let mut listed = 0;
    for line in text.lines().skip(1) {
        let mut parts = line.splitn(4, ' ');
        let (Some("file"), Some(size), Some(sum), Some(name)) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(bad("a manifest line that is not understood"));
        };
        let path = directory.join(name);
        let wanted: u64 = size
            .parse()
            .map_err(|_| bad("a size that is not a number"))?;
        if fs::metadata(&path)?.len() != wanted {
            return Err(bad("a file of another size than its manifest says"));
        }
        if deep && hex(summed(&path)?.1) != sum {
            return Err(bad("a file that differs from its manifest"));
        }
        listed += 1;
    }
    if listed == 0 {
        return Err(bad("a manifest that lists nothing"));
    }
    Ok(())
}
