//! What holds for a program given to another machine: it needs only the C
//! library of the system, no newer than [`NEWEST_GLIBC`], looks for libraries
//! nowhere on the machine that built it and names no folder of it.
//!
//! The builder uses this for the library of a game, and `xtask` packages the
//! editor with this same file, so it depends on nothing but the standard
//! library.

use std::path::Path;

/// The libraries every Linux system has, by their names.
const SYSTEM: [&str; 7] = [
    "libc.so.6",
    "libm.so.6",
    "libgcc_s.so.1",
    "libpthread.so.0",
    "libdl.so.2",
    "librt.so.1",
    "ld-linux-x86-64.so.2",
];

/// The newest C library a program may ask for. What is linked on a system takes
/// its versions, and 2.44 has newer mathematical functions.
pub const NEWEST_GLIBC: (u32, u32) = (2, 44);

/// The start of an ELF file of 64 bits, least significant byte first.
const IDENT: [u8; 6] = [0x7f, b'E', b'L', b'F', 2, 1];
/// A position independent program or a shared library.
const SHARED: u16 = 3;
const X86_64: u16 = 62;
/// The size of the header of a section, and of an entry of the dynamic table.
const SECTION: usize = 64;
const DYNAMIC: usize = 16;
/// A section that takes no room in the file.
const NO_BYTES: u32 = 8;
const NEEDED: u64 = 1;
const RPATH: u64 = 15;
const RUNPATH: u64 = 29;

/// The flags, as `CARGO_ENCODED_RUSTFLAGS` takes them, of a program that keeps
/// no path of this machine: each folder is written as its short name, and where
/// two apply the later one does.
pub fn flags(folders: &[(&Path, &str)]) -> String {
    let flags: Vec<String> = folders
        .iter()
        .map(|(folder, name)| {
            let from = folder.to_string_lossy();
            ["--remap-path-prefix=", &from, "=", name].concat()
        })
        .collect();
    flags.join("\u{1f}")
}

/// Whether `program` names `folder`.
pub fn names_folder(program: &[u8], folder: &str) -> bool {
    let wanted = folder.as_bytes();
    !wanted.is_empty() && program.windows(wanted.len()).any(|at| at == wanted)
}

fn half(held: &[u8], at: usize) -> Option<u16> {
    let bytes = held.get(at..)?.first_chunk()?;
    Some(u16::from_le_bytes(*bytes))
}

fn word(held: &[u8], at: usize) -> Option<u32> {
    let bytes = held.get(at..)?.first_chunk()?;
    Some(u32::from_le_bytes(*bytes))
}

fn long(held: &[u8], at: usize) -> Option<u64> {
    let bytes = held.get(at..)?.first_chunk()?;
    Some(u64::from_le_bytes(*bytes))
}

fn size(held: u64) -> Option<usize> {
    usize::try_from(held).ok()
}

/// The text that ends at the first zero from `at` of a table of names.
fn text(table: &[u8], at: usize) -> Option<&[u8]> {
    let held = table.get(at..)?;
    held.get(..held.iter().position(|byte| *byte == 0)?)
}

/// What one section of a program holds.
pub struct Section<'a> {
    pub bytes: &'a [u8],
    /// How many records it has, where the kind of section says it.
    pub records: u32,
    /// The table of the names its records point into, when it names one.
    pub names: &'a [u8],
}

/// The sections of a program, by their headers.
struct Sections<'a> {
    program: &'a [u8],
    table: &'a [u8],
}

impl<'a> Sections<'a> {
    fn of(program: &'a [u8]) -> Option<Self> {
        if !program.starts_with(&IDENT)
            || half(program, 16)? != SHARED
            || half(program, 18)? != X86_64
            || usize::from(half(program, 58)?) != SECTION
        {
            return None;
        }
        let start = size(long(program, 40)?)?;
        let length = usize::from(half(program, 60)?).checked_mul(SECTION)?;
        let table = program.get(start..start.checked_add(length)?)?;
        (!table.is_empty()).then_some(Self { program, table })
    }

    fn header(&self, number: usize) -> Option<&'a [u8]> {
        let start = number.checked_mul(SECTION)?;
        self.table.get(start..start.checked_add(SECTION)?)
    }

    fn bytes(&self, header: &[u8]) -> Option<&'a [u8]> {
        if word(header, 4)? == NO_BYTES {
            return Some(&[]);
        }
        let start = size(long(header, 24)?)?;
        let end = start.checked_add(size(long(header, 32)?)?)?;
        self.program.get(start..end)
    }

    /// The section called `name`: `Some(None)` when the program has none, and
    /// `None` when its headers cannot be read.
    fn find(&self, name: &str) -> Option<Option<Section<'a>>> {
        let strings = usize::from(half(self.program, 62)?);
        let strings = self.bytes(self.header(strings)?)?;
        for header in self.table.as_chunks::<SECTION>().0 {
            if text(strings, usize::try_from(word(header, 0)?).ok()?)? != name.as_bytes() {
                continue;
            }
            let link = usize::try_from(word(header, 40)?).ok()?;
            return Some(Some(Section {
                bytes: self.bytes(header)?,
                records: word(header, 44)?,
                names: self.bytes(self.header(link)?)?,
            }));
        }
        Some(None)
    }
}

/// The section of `program` called `name`, when it can be read and has one.
pub fn section<'a>(program: &'a [u8], name: &str) -> Option<Section<'a>> {
    Sections::of(program)?.find(name)?
}

/// What the dynamic table of a program says by name: each needed library and
/// each folder it looks for libraries in, with the tag of its entry.
fn entries(dynamic: &Section) -> Option<Vec<(u64, String)>> {
    let mut found = Vec::new();
    for entry in dynamic.bytes.as_chunks::<DYNAMIC>().0 {
        let (tag, value) = (long(entry, 0)?, long(entry, 8)?);
        if tag == 0 {
            return Some(found);
        }
        if [NEEDED, RPATH, RUNPATH].contains(&tag) {
            let name = text(dynamic.names, size(value)?)?;
            found.push((tag, String::from_utf8_lossy(name).into_owned()));
        }
    }
    // A table without its end was cut off.
    None
}

/// What the dynamic table of a program asks of the loader that is wrong.
fn loaded(dynamic: &Section, found: &mut Vec<String>) -> Option<()> {
    for (tag, named) in entries(dynamic)? {
        if tag == NEEDED {
            if !SYSTEM.contains(&named.as_str()) {
                found.push(["it needs ", &named].concat());
            }
            continue;
        }
        // Only a path from the program's own folder holds on another machine.
        let own = |path: &str| path.starts_with("$ORIGIN") || path.starts_with("${ORIGIN}");
        for path in named.split(':').filter(|path| !own(path)) {
            found.push(["it looks for libraries in \"", path, "\""].concat());
        }
    }
    Some(())
}

/// Whether the version of the C library `name` asks for is one a player has. A
/// name without a number stands for a feature of a newer loader.
fn old_enough(name: &str) -> bool {
    let Some(version) = name.strip_prefix("GLIBC_") else {
        return true;
    };
    let mut parts = version.split('.').map(str::parse::<u32>);
    matches!(
        (parts.next(), parts.next()),
        (Some(Ok(major)), Some(Ok(minor))) if (major, minor) <= NEWEST_GLIBC
    )
}

/// The versions a program asks of its libraries that are too new.
fn versions(required: &Section, found: &mut Vec<String>) -> Option<()> {
    let held = required.bytes;
    let mut at = 0_usize;
    for _ in 0..required.records {
        let count = half(held, at.checked_add(2)?)?;
        let mut one = at.checked_add(usize::try_from(word(held, at.checked_add(8)?)?).ok()?)?;
        for _ in 0..count {
            let name = usize::try_from(word(held, one.checked_add(8)?)?).ok()?;
            let name = String::from_utf8_lossy(text(required.names, name)?);
            if !old_enough(&name) {
                let newest = [NEWEST_GLIBC.0.to_string(), NEWEST_GLIBC.1.to_string()].join(".");
                found.push(["it needs ", &name, ", newer than GLIBC_", &newest].concat());
            }
            one = one.checked_add(usize::try_from(word(held, one.checked_add(12)?)?).ok()?)?;
        }
        at = at.checked_add(usize::try_from(word(held, at.checked_add(12)?)?).ok()?)?;
    }
    Some(())
}

/// What keeps `program` from running on another machine, one reason each;
/// `None` when it cannot be read as an x86-64 program of this system.
pub fn unportable(program: &[u8]) -> Option<Vec<String>> {
    let sections = Sections::of(program)?;
    let mut found = Vec::new();
    loaded(&section(program, ".dynamic")?, &mut found)?;
    if let Some(required) = sections.find(".gnu.version_r")? {
        versions(&required, &mut found)?;
    }
    Some(found)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{NEEDED, entries, flags, names_folder, section, unportable};
    use std::path::Path;

    const DYNAMIC: u32 = 6;
    const STRINGS: u32 = 3;
    const PROGBITS: u32 = 1;
    const VERSIONS: u32 = 0x6fff_fffe;

    /// What a made-up program asks for and carries.
    #[derive(Default)]
    pub(crate) struct Elf<'a> {
        pub needed: &'a [&'a str],
        pub runpath: Option<&'a str>,
        /// The versions it asks of its C library.
        pub versions: &'a [&'a str],
        /// Sections of its own, each with one byte.
        pub carried: &'a [&'a str],
    }

    fn named(table: &mut Vec<u8>, name: &str) -> u64 {
        let at = table.len() as u64;
        table.extend_from_slice(name.as_bytes());
        table.push(0);
        at
    }

    impl Elf<'_> {
        /// The smallest shared object that says it.
        pub(crate) fn bytes(&self) -> Vec<u8> {
            let mut strings = vec![0_u8];
            let mut dynamic = Vec::new();
            let mut entry = |tag: u64, value: u64| {
                dynamic.extend_from_slice(&tag.to_le_bytes());
                dynamic.extend_from_slice(&value.to_le_bytes());
            };
            for name in self.needed {
                entry(NEEDED, named(&mut strings, name));
            }
            if let Some(path) = self.runpath {
                entry(29, named(&mut strings, path));
            }
            entry(0, 0);
            let mut required = Vec::new();
            let count = self.versions.len() as u16;
            required.extend_from_slice(&1_u16.to_le_bytes());
            required.extend_from_slice(&count.to_le_bytes());
            for held in [0_u32, 16, 0] {
                required.extend_from_slice(&held.to_le_bytes());
            }
            for name in self.versions {
                let at = named(&mut strings, name) as u32;
                required.extend_from_slice(&[0; 8]);
                required.extend_from_slice(&at.to_le_bytes());
                required.extend_from_slice(&16_u32.to_le_bytes());
            }

            // Name, kind, what it holds, the section of its names and records.
            let mut sections = vec![
                ("", 0, Vec::new(), 0_u32, 0_u32),
                (".shstrtab", STRINGS, Vec::new(), 0, 0),
                (".dynstr", STRINGS, strings, 0, 0),
                (".dynamic", DYNAMIC, dynamic, 2, 0),
                (".gnu.version_r", VERSIONS, required, 2, 1),
            ];
            for name in self.carried {
                sections.push((name, PROGBITS, vec![0], 0, 0));
            }
            let mut names = vec![0_u8];
            let at: Vec<u64> = sections
                .iter()
                .map(|held| named(&mut names, held.0))
                .collect();
            if let Some(held) = sections.get_mut(1) {
                held.2 = names;
            }

            let mut body = vec![0_u8; 64];
            let mut headers = Vec::new();
            for ((_, kind, held, link, records), name) in sections.iter().zip(at) {
                let start = body.len() as u64;
                body.extend_from_slice(held);
                let name = name as u32;
                headers.extend_from_slice(&name.to_le_bytes());
                headers.extend_from_slice(&kind.to_le_bytes());
                for value in [0, 0, start, held.len() as u64] {
                    headers.extend_from_slice(&value.to_le_bytes());
                }
                headers.extend_from_slice(&link.to_le_bytes());
                headers.extend_from_slice(&records.to_le_bytes());
                headers.extend_from_slice(&[0; 16]);
            }
            let table = body.len() as u64;
            body.extend_from_slice(&headers);
            let count = sections.len() as u16;
            let header: [(usize, &[u8]); 7] = [
                (0, &super::IDENT),
                (16, &3_u16.to_le_bytes()),
                (18, &62_u16.to_le_bytes()),
                (40, &table.to_le_bytes()),
                (58, &64_u16.to_le_bytes()),
                (60, &count.to_le_bytes()),
                (62, &1_u16.to_le_bytes()),
            ];
            for (at, held) in header {
                if let Some(to) = body.get_mut(at..at + held.len()) {
                    to.copy_from_slice(held);
                }
            }
            body
        }
    }

    fn told(held: &Elf) -> Option<Vec<String>> {
        unportable(&held.bytes())
    }

    #[test]
    fn a_folder_is_found_only_as_it_is_written() {
        assert!(names_folder(b"at /home/ada/x", "/home/ada"));
        assert!(!names_folder(b"at /home/Ada/x", "/home/ada"));
        assert!(!names_folder(b"at cargo/registry", "/home/ada"));
        assert!(!names_folder(b"anything", ""));
    }

    #[test]
    fn a_folder_is_written_by_its_short_name() {
        let held = flags(&[
            (Path::new("/home/ada"), "home"),
            (Path::new("/home/ada/.cargo"), "cargo"),
        ]);
        assert_eq!(
            held,
            "--remap-path-prefix=/home/ada=home\u{1f}--remap-path-prefix=/home/ada/.cargo=cargo"
        );
    }

    #[test]
    fn a_program_that_needs_more_than_the_system_is_told() {
        let system = Elf {
            needed: &["libc.so.6", "libgcc_s.so.1", "ld-linux-x86-64.so.2"],
            runpath: Some("$ORIGIN:${ORIGIN}/lib"),
            versions: &["GLIBC_2.2.5", "GLIBC_2.44"],
            ..Elf::default()
        };
        assert_eq!(told(&system), Some(Vec::new()));
        let other = Elf {
            needed: &["libc.so.6", "libssl.so.3"],
            ..Elf::default()
        };
        let said = String::from("it needs libssl.so.3");
        assert_eq!(told(&other), Some(vec![said]));
    }

    #[test]
    fn a_newer_c_library_than_players_have_is_told() {
        for version in [
            "GLIBC_2.45",
            "GLIBC_3.0",
            "GLIBC_ABI_DT_RELR",
            "GLIBC_PRIVATE",
        ] {
            let held = Elf {
                versions: &["GLIBC_2.34", version],
                ..Elf::default()
            };
            let said = ["it needs ", version, ", newer than GLIBC_2.44"].concat();
            assert_eq!(told(&held), Some(vec![said]));
        }
    }

    #[test]
    fn a_folder_of_libraries_outside_the_program_is_told() {
        for path in ["/home/ada/lib", "lib", "", "$ORIGIN:/usr/local/lib"] {
            let held = Elf {
                runpath: Some(path),
                ..Elf::default()
            };
            let found = told(&held).map(|found| found.len());
            assert_eq!(found, Some(1), "{path}");
        }
    }

    #[test]
    fn what_cannot_be_read_whole_is_no_program() -> Result<(), Box<dyn std::error::Error>> {
        let whole = Elf {
            needed: &["libc.so.6"],
            ..Elf::default()
        }
        .bytes();
        for length in 0..whole.len() {
            let cut = whole.get(..length).ok_or("short")?;
            assert_eq!(unportable(cut), None, "{length}");
        }
        assert_eq!(unportable(b"not a program"), None);
        // A program the linker of this machine made.
        let real = std::fs::read(std::env::current_exe()?)?;
        assert!(unportable(&real).is_some());
        let dynamic = section(&real, ".dynamic").ok_or("no dynamic table")?;
        let found = entries(&dynamic).ok_or("not read")?;
        assert!(
            found.contains(&(NEEDED, String::from("libc.so.6"))),
            "{found:?}"
        );
        Ok(())
    }
}
