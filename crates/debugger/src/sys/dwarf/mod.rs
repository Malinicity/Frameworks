//! Positions and names of the loaded libraries, from the debug information
//! they carry. Addresses given and answered are those of the process; what a
//! file states is relative to the load bias of its module.

use super::Target;
use super::ptrace::named;
use gimli::{AttributeValue, DebugInfoOffset};
use object::read::elf::ElfFile64;
use object::{Object, ObjectSection, SectionFlags};
use std::fmt::Display;
use std::io;
use std::ops::Range;
use std::path::Path;

mod lines;
mod locals;
mod passed;
mod symbols;

type Slice<'a> = gimli::EndianSlice<'a, gimli::LittleEndian>;
type Dwarf<'a> = gimli::Dwarf<Slice<'a>>;
type Unit<'a> = gimli::Unit<Slice<'a>>;
type Entry<'a> = gimli::DebuggingInformationEntry<Slice<'a>>;

/// Where a file says its code and its data are loaded. What the debug
/// information places elsewhere was left out of the image by the linker.
#[derive(Default)]
struct Layout {
    code: Vec<Range<u64>>,
    data: Vec<Range<u64>>,
}

impl Layout {
    fn of(file: &ElfFile64<'_>) -> Self {
        let mut layout = Self::default();
        for section in file.sections() {
            let SectionFlags::Elf { sh_flags, .. } = section.flags() else {
                continue;
            };
            if !sh_flags.contains(object::elf::SHF_ALLOC) {
                continue;
            }
            let span = section.address()..section.address().saturating_add(section.size());
            if sh_flags.contains(object::elf::SHF_EXECINSTR) {
                layout.code.push(span);
            } else {
                layout.data.push(span);
            }
        }
        layout
    }

    fn is_code(&self, address: u64) -> bool {
        self.code.iter().any(|span| span.contains(&address))
    }

    fn is_data(&self, address: u64) -> bool {
        self.data.iter().any(|span| span.contains(&address))
    }
}

/// What was indexed of one loaded file.
pub(super) struct Symbols {
    /// The debug sections, kept to read the frames of a function when asked.
    sections: gimli::DwarfSections<Vec<u8>>,
    lines: lines::Lines,
    names: symbols::Names,
}

fn unreadable(error: impl Display) -> io::Error {
    let why = ["read the debug information: ", &error.to_string()].concat();
    io::Error::new(io::ErrorKind::InvalidData, why)
}

fn dwarf_of(sections: &gimli::DwarfSections<Vec<u8>>) -> Dwarf<'_> {
    sections.borrow(|held| gimli::EndianSlice::new(held, gimli::LittleEndian))
}

/// The place in the debug information of the entry that `value` of an entry
/// of `unit` refers to.
fn referred(unit: &Unit<'_>, value: AttributeValue<Slice<'_>>) -> Option<usize> {
    match value {
        AttributeValue::UnitRef(at) => {
            let start = unit.header.debug_info_offset()?;
            start.0.checked_add(at.0)
        }
        AttributeValue::DebugInfoRef(DebugInfoOffset(at)) => Some(at),
        _ => None,
    }
}

/// What the entry says it is a concrete or later form of.
fn original(unit: &Unit<'_>, entry: &Entry<'_>) -> Option<usize> {
    let value = entry
        .attr_value(gimli::DW_AT_specification)
        .or_else(|| entry.attr_value(gimli::DW_AT_abstract_origin))?;
    referred(unit, value)
}

fn index(dwarf: &Dwarf<'_>, layout: &Layout) -> gimli::Result<(lines::Lines, symbols::Names)> {
    let mut lines = lines::Lines::default();
    let mut names = symbols::Gathering::default();
    let mut units = dwarf.units();
    while let Some(header) = units.next()? {
        let unit = dwarf.unit(header)?;
        lines.add(dwarf, &unit, layout)?;
        names.add(dwarf, &unit, layout)?;
    }
    lines.finish();
    Ok((lines, names.finish()))
}

impl Symbols {
    fn read(path: &Path) -> io::Result<Self> {
        let bytes = std::fs::read(path).map_err(|error| named("read the library", &error))?;
        let file: ElfFile64<'_> = ElfFile64::parse(bytes.as_slice()).map_err(unreadable)?;
        if !file.is_little_endian() {
            return Err(unreadable("the file is not for this processor"));
        }
        let told = [".debug_info", ".debug_line"];
        if told.iter().any(|name| file.section_by_name(name).is_none()) {
            let why = "the library carries no debug information";
            return Err(io::Error::new(io::ErrorKind::NotFound, why));
        }
        let sections = gimli::DwarfSections::load(|id| -> io::Result<Vec<u8>> {
            let Some(section) = file.section_by_name(id.name()) else {
                return Ok(Vec::new());
            };
            // A compressed section is refused here, and says so.
            let held = section.uncompressed_data().map_err(unreadable)?;
            Ok(held.into_owned())
        })?;
        let layout = Layout::of(&file);
        let (lines, names) = index(&dwarf_of(&sections), &layout).map_err(unreadable)?;
        Ok(Self {
            sections,
            lines,
            names,
        })
    }
}

impl Target {
    /// Index the debug information of the file at `path`, mapped at `base`.
    pub fn load_symbols(&mut self, base: u64, path: &Path) -> io::Result<()> {
        if self.symbols.contains_key(&base) {
            let why = "load symbols: there are some at that address already";
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, why));
        }
        let symbols = Symbols::read(path)?;
        self.symbols.insert(base, symbols);
        Ok(())
    }

    /// Forget what was indexed for the module at `base`.
    pub fn unload_symbols(&mut self, base: u64) -> io::Result<()> {
        if self.symbols.remove(&base).is_none() {
            let why = "unload symbols: none are loaded at that address";
            return Err(io::Error::new(io::ErrorKind::NotFound, why));
        }
        Ok(())
    }

    /// Each indexed module that may hold `address`, with the address as its
    /// file states it.
    fn indexed(&self, address: u64) -> impl Iterator<Item = (&Symbols, u64)> {
        let held = self.symbols.iter();
        held.filter_map(move |(base, symbols)| Some((symbols, address.checked_sub(*base)?)))
    }
}

#[cfg(test)]
mod tests {
    use super::Target;
    use std::io::Write;
    use std::time::Instant;

    /// A library can be unloaded and mapped again where it was.
    #[test]
    fn a_module_loaded_again_loads_as_the_first_time() -> std::io::Result<()> {
        let program = std::env::current_exe()?;
        let mut target = Target::own()?;
        for _ in 0..2 {
            target.load_symbols(0x7000_0000, &program)?;
            target.unload_symbols(0x7000_0000)?;
        }
        assert!(target.unload_symbols(0x7000_0000).is_err());
        Ok(())
    }

    /// What indexing a file takes, written to the error output. The file is
    /// the one `DEBUGGER_INDEXED_LIBRARY` names, or this test program, whose
    /// lines must then be found:
    /// `cargo test -p debugger indexing_cost -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement over a large file"]
    fn indexing_cost() -> std::io::Result<()> {
        const BASE: u64 = 0x7000_0000;
        let named = std::env::var_os("DEBUGGER_INDEXED_LIBRARY");
        let own = named.is_none();
        let path = match named {
            Some(path) => std::path::PathBuf::from(path),
            None => std::env::current_exe()?,
        };
        let size = std::fs::metadata(&path)?.len() / 1024;
        let mut target = Target::own()?;
        let (before, _) = resident()?;
        let mut taken = [0u128; 5];
        let mut held = 0;
        for (round, slot) in taken.iter_mut().enumerate() {
            if round > 0 {
                target.unload_symbols(BASE)?;
            }
            let start = Instant::now();
            target.load_symbols(BASE, &path)?;
            *slot = start.elapsed().as_millis();
            if round == 0 {
                held = resident()?.0.saturating_sub(before);
            }
        }
        let (_, peak) = resident()?;
        if own {
            let line = line!();
            let address = target.address_of("sys/dwarf/mod.rs", line - 1);
            let address = address?.ok_or(std::io::ErrorKind::NotFound)?;
            let found = target.line_at(address)?.map(|(_, line)| line);
            assert_eq!(found, Some(line - 1));
        }
        let told = [
            "file KiB ",
            &size.to_string(),
            ", index ms in turn ",
            &taken.map(|ms| ms.to_string()).join(" "),
            ", resident KiB held after the first ",
            &held.to_string(),
            ", peak of the process ",
            &peak.to_string(),
            "\n",
        ];
        std::io::stderr().write_all(told.concat().as_bytes())
    }

    /// The memory of this process that is resident now, and the most that was,
    /// in KiB.
    fn resident() -> std::io::Result<(u64, u64)> {
        let status = std::fs::read_to_string("/proc/self/status")?;
        let of = |name: &str| {
            let mut lines = status.lines();
            let held = lines.find_map(|line| line.strip_prefix(name))?;
            held.split_whitespace().next()?.parse().ok()
        };
        let both = of("VmRSS:").zip(of("VmHWM:"));
        both.ok_or_else(|| std::io::ErrorKind::InvalidData.into())
    }

    #[test]
    fn what_is_no_library_with_debug_information_is_refused() -> std::io::Result<()> {
        let mut target = Target::own()?;
        for path in ["/proc/self/maps", "/nothing/here"] {
            let loaded = target.load_symbols(0x7000_0000, std::path::Path::new(path));
            assert!(loaded.is_err(), "{path}");
        }
        assert!(target.unload_symbols(0x7000_0000).is_err());
        Ok(())
    }
}
