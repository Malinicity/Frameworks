//! What holds for a program given to another machine: it needs no Visual C++
//! redistributable and names no folder of the machine that built it.
//!
//! The builder uses this for the library of a game, and `xtask` packages the
//! editor with this same file, so it depends on nothing but the standard
//! library.

use std::path::Path;

/// The C runtime is linked in, so the machine that runs it installs nothing.
pub const STATIC_RUNTIME: &str = "-Ctarget-feature=+crt-static";

/// The first letters of the libraries the redistributable installs. Windows has
/// an `msvcp_win.dll` and an `msvcrt.dll` of its own, which are not among them.
const REDISTRIBUTED: [&str; 8] = [
    "vcruntime1",
    "msvcp1",
    "msvcr1",
    "concrt1",
    "vccorlib1",
    "vcomp1",
    "vcamp1",
    "ucrtbased",
];

/// The flags, as `CARGO_ENCODED_RUSTFLAGS` takes them, of a program that keeps
/// no path of this machine: each folder is written as its short name, and where
/// two apply the later one does.
pub fn flags(folders: &[(&Path, &str)]) -> String {
    let mut flags = vec![
        String::from(STATIC_RUNTIME),
        // The linker writes where the symbols are; only their name is kept.
        String::from("-Clink-arg=/PDBALTPATH:%_PDB%"),
    ];
    for (folder, name) in folders {
        let from = folder.to_string_lossy();
        flags.push(["--remap-path-prefix=", &from, "=", name].concat());
    }
    flags.join("\u{1f}")
}

/// Whether `held` has `needle`, written in bytes or in UTF-16.
fn holds(held: &[u8], needle: &str) -> bool {
    let narrow = needle.as_bytes().to_vec();
    let wide: Vec<u8> = needle.encode_utf16().flat_map(u16::to_le_bytes).collect();
    [narrow, wide]
        .iter()
        .filter(|wanted| !wanted.is_empty())
        .any(|wanted| held.windows(wanted.len()).any(|at| at == wanted))
}

/// Whether `lowered`, a program in ASCII lower case, names `folder`, with
/// either separator.
pub fn names_folder(lowered: &[u8], folder: &str) -> bool {
    let folder = folder.to_ascii_lowercase();
    holds(lowered, &folder) || holds(lowered, &folder.replace('\\', "/"))
}

/// The bytes of `held` from `at`.
fn from(held: &[u8], at: u32) -> Option<&[u8]> {
    held.get(usize::try_from(at).ok()?..)
}

fn half(held: &[u8], at: u32) -> Option<u16> {
    from(held, at)?
        .first_chunk()
        .map(|bytes| u16::from_le_bytes(*bytes))
}

fn word(held: &[u8], at: u32) -> Option<u32> {
    from(held, at)?
        .first_chunk()
        .map(|bytes| u32::from_le_bytes(*bytes))
}

/// The libraries a 64-bit Windows program imports, at once or when first used,
/// in lower case; `None` when it cannot be read as one.
fn imports(program: &[u8]) -> Option<Vec<String>> {
    if !program.starts_with(b"MZ") {
        return None;
    }
    let header = word(program, 0x3c)?;
    if !from(program, header)?.starts_with(b"PE\0\0") {
        return None;
    }
    let count = half(program, header.checked_add(6)?)?;
    let size = half(program, header.checked_add(20)?)?;
    let optional = header.checked_add(24)?;
    if half(program, optional)? != 0x20b {
        return None;
    }
    let directories = word(program, optional.checked_add(108)?)?;
    let table = optional.checked_add(u32::from(size))?;
    // Where in the file what is loaded at `address` is.
    let placed = |address: u32| {
        (0..u32::from(count)).find_map(|section| {
            let at = table.checked_add(section.checked_mul(40)?)?;
            let held = word(program, at.checked_add(8)?)?;
            let start = word(program, at.checked_add(12)?)?;
            let written = word(program, at.checked_add(16)?)?;
            let offset = address.checked_sub(start)?;
            if offset >= held.max(written) {
                return None;
            }
            word(program, at.checked_add(20)?)?.checked_add(offset)
        })
    };
    let mut found = Vec::new();
    // Each table by its number, the size of its entries and where the name is.
    for (directory, entry, name) in [(1, 20_u32, 12), (13, 32, 4)] {
        if directory >= directories {
            continue;
        }
        let at = optional.checked_add(112 + directory * 8)?;
        let start = word(program, at)?;
        if start == 0 {
            continue;
        }
        let mut at = placed(start)?;
        loop {
            let address = word(program, at.checked_add(name)?)?;
            if address == 0 {
                break;
            }
            let text = from(program, placed(address)?)?;
            let end = text.iter().position(|byte| *byte == 0)?;
            found.push(String::from_utf8_lossy(text.get(..end)?).to_ascii_lowercase());
            at = at.checked_add(entry)?;
        }
    }
    Some(found)
}

/// The libraries of the redistributable that `program` imports; `None` when its
/// imports cannot be read.
pub fn redistributable(program: &[u8]) -> Option<Vec<String>> {
    let mut found = imports(program)?;
    found.retain(|name| REDISTRIBUTED.iter().any(|start| name.starts_with(start)));
    Some(found)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{flags, imports, names_folder, redistributable};
    use std::path::Path;

    #[test]
    fn a_path_is_found_however_it_was_written() {
        let wide: Vec<u8> = "at c:\\users\\ada"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert!(names_folder(&wide, r"C:\Users\Ada"));
        assert!(names_folder(br"at c:\users\ada\x", r"C:\Users\Ada"));
        assert!(names_folder(b"at c:/users/ada/x", r"C:\Users\Ada"));
        assert!(!names_folder(b"at cargo/registry", r"C:\Users\Ada"));
        assert!(!names_folder(b"anything", ""));
    }

    #[test]
    fn a_folder_is_written_by_its_short_name() {
        let held = flags(&[(Path::new(r"C:\Users\Ada"), "home")]);
        let written = r"--remap-path-prefix=C:\Users\Ada=home";
        assert_eq!(held.split('\u{1f}').next_back(), Some(written));
        assert!(held.starts_with("-Ctarget-feature=+crt-static\u{1f}"));
    }

    /// The smallest program that imports one library.
    pub(crate) fn importing(library: &str) -> Option<Vec<u8>> {
        let mut program = vec![0_u8; 0x400];
        let mut put = |at: usize, bytes: &[u8]| {
            let to = program.get_mut(at..at + bytes.len())?;
            to.copy_from_slice(bytes);
            Some(())
        };
        put(0, b"MZ")?;
        put(0x3c, &0x40_u32.to_le_bytes())?;
        put(0x40, b"PE\0\0")?;
        put(0x46, &1_u16.to_le_bytes())?;
        put(0x54, &240_u16.to_le_bytes())?;
        put(0x58, &0x20b_u16.to_le_bytes())?;
        put(0x58 + 108, &16_u32.to_le_bytes())?;
        put(0x58 + 120, &0x1000_u32.to_le_bytes())?;
        let section = 0x58 + 240;
        for (at, held) in [(8, 0x200_u32), (12, 0x1000), (16, 0x200), (20, 0x200)] {
            put(section + at, &held.to_le_bytes())?;
        }
        put(0x200 + 12, &0x1040_u32.to_le_bytes())?;
        put(0x240, library.as_bytes())?;
        Some(program)
    }

    #[test]
    fn a_program_that_needs_the_redistributable_is_told() -> Result<(), Box<dyn std::error::Error>>
    {
        let needs = importing("VCRUNTIME140.dll").ok_or("no program")?;
        let found = redistributable(&needs).ok_or("not read")?;
        assert_eq!(found, ["vcruntime140.dll"]);
        let own = importing("msvcp_win.dll").ok_or("no program")?;
        assert_eq!(redistributable(&own), Some(Vec::new()));
        assert_eq!(redistributable(b"not a program"), None);
        assert_eq!(redistributable(needs.get(..0x220).ok_or("short")?), None);
        // A program the linker of this machine made.
        let real = std::fs::read(std::env::current_exe()?)?;
        let found = imports(&real).ok_or("not read")?;
        assert!(found.iter().any(|name| name == "kernel32.dll"), "{found:?}");
        Ok(())
    }
}
