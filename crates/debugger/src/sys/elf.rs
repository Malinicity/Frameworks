//! What the tracer reads of an ELF image outside its debug information: what
//! its program headers load, where its unwinding tables are and what it
//! exports.

use object::elf::{FileHeader64, PF_X, PT_GNU_EH_FRAME, PT_LOAD};
use object::read::elf::{ElfFile64, FileHeader, ProgramHeader};
use object::{Endianness, Object, ObjectSymbol};
use std::io;
use std::ops::Range;

/// The bytes of the header of a 64-bit file.
const HEADER: usize = 64;

/// What the program headers of an image say, as addresses its file states.
pub(super) struct Segments {
    loads: Vec<Load>,
    /// Where the index of the unwinding tables is.
    pub(super) eh_frame_hdr: Option<Range<u64>>,
}

struct Load {
    span: Range<u64>,
    executable: bool,
}

impl Segments {
    /// The lowest address a segment asks to be loaded at.
    pub(super) fn lowest(&self) -> Option<u64> {
        self.loads.iter().map(|load| load.span.start).min()
    }

    /// Whether `address` is in a segment that holds code.
    pub(super) fn is_code(&self, address: u64) -> bool {
        let mut loads = self.loads.iter();
        loads.any(|load| load.executable && load.span.contains(&address))
    }

    /// Where the segment that holds `address` ends.
    pub(super) fn end_of(&self, address: u64) -> Option<u64> {
        let mut loads = self.loads.iter();
        let load = loads.find(|load| load.span.contains(&address))?;
        Some(load.span.end)
    }
}

/// The program headers of the image mapped at `start`, read through `read`;
/// `None` when no image is there.
pub(super) fn segments(
    start: u64,
    read: impl Fn(u64, &mut [u8]) -> io::Result<()>,
) -> Option<Segments> {
    let mut bytes = vec![0; HEADER];
    read(start, &mut bytes).ok()?;
    let header = FileHeader64::<Endianness>::parse(bytes.as_slice()).ok()?;
    let endian = header.endian().ok()?;
    let table =
        usize::from(header.e_phentsize(endian)).checked_mul(usize::from(header.e_phnum(endian)))?;
    let end = usize::try_from(header.e_phoff(endian))
        .ok()?
        .checked_add(table)?;
    bytes.resize(end.max(HEADER), 0);
    read(start, &mut bytes).ok()?;
    let header = FileHeader64::<Endianness>::parse(bytes.as_slice()).ok()?;
    let headers = header.program_headers(endian, bytes.as_slice()).ok()?;
    let mut segments = Segments {
        loads: Vec::new(),
        eh_frame_hdr: None,
    };
    for held in headers {
        let start = held.p_vaddr(endian);
        let span = start..start.checked_add(held.p_memsz(endian))?;
        let kind = held.p_type(endian);
        if kind == PT_LOAD {
            let executable = held.p_flags(endian).contains(PF_X);
            segments.loads.push(Load { span, executable });
        } else if kind == PT_GNU_EH_FRAME {
            segments.eh_frame_hdr = Some(span);
        }
    }
    Some(segments)
}

/// The value of each of `names` among the dynamic symbols of the file held in
/// `bytes`, in order; `None` unless it has every one.
pub(super) fn exported<const N: usize>(bytes: &[u8], names: [&str; N]) -> Option<[u64; N]> {
    let file: ElfFile64<'_> = ElfFile64::parse(bytes).ok()?;
    let mut found = [None; N];
    for symbol in file.dynamic_symbols() {
        let Ok(name) = symbol.name_bytes() else {
            continue;
        };
        for (wanted, value) in names.iter().zip(&mut found) {
            if name == wanted.as_bytes() {
                *value = Some(symbol.address());
            }
        }
    }
    let mut values = [0; N];
    for (value, found) in values.iter_mut().zip(found) {
        *value = found?;
    }
    Some(values)
}
