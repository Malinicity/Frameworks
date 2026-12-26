//! Between addresses and source lines.

use super::super::Target;
use super::{Dwarf, Layout, Slice, Unit};
use std::collections::HashMap;
use std::ffi::OsStr;
use std::io;
use std::ops::Range;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

/// From this address on, until the next row, the code is of this line.
#[derive(Clone, Copy)]
struct Row {
    address: u64,
    /// 0 when the compiler gives the code none.
    line: u32,
    file: usize,
    /// A place a breakpoint of the line may stand.
    statement: bool,
}

/// Rows of one contiguous run of code, ascending by address.
struct Sequence {
    start: u64,
    end: u64,
    rows: Range<usize>,
}

/// The line programs of a file. Code the compiler gives no line is read as of
/// the line before it in the same sequence, and can be told apart.
#[derive(Default)]
pub(super) struct Lines {
    files: Vec<String>,
    ids: HashMap<String, usize>,
    rows: Vec<Row>,
    /// Sorted by where they start.
    sequences: Vec<Sequence>,
    /// Where the prologues of functions end, sorted.
    prologues: Vec<u64>,
}

/// The whole path of a file of a line program.
pub(super) fn path_of(
    dwarf: &Dwarf<'_>,
    unit: &Unit<'_>,
    header: &gimli::LineProgramHeader<Slice<'_>>,
    index: u64,
) -> gimli::Result<String> {
    let file = header
        .file(index)
        .ok_or(gimli::Error::MissingFileEntryFormatPath)?;
    let mut path = PathBuf::new();
    if let Some(folder) = unit.comp_dir {
        path.push(OsStr::from_bytes(folder.slice()));
    }
    // The first folder is the one of the compilation, which is there already.
    if file.directory_index() != 0
        && let Some(folder) = file.directory(header)
    {
        path.push(OsStr::from_bytes(dwarf.attr_string(unit, folder)?.slice()));
    }
    let name = dwarf.attr_string(unit, file.path_name())?;
    path.push(OsStr::from_bytes(name.slice()));
    Ok(path.to_string_lossy().into_owned())
}

impl Lines {
    fn intern(&mut self, path: String) -> usize {
        if let Some(id) = self.ids.get(&path) {
            return *id;
        }
        let id = self.files.len();
        self.ids.insert(path.clone(), id);
        self.files.push(path);
        id
    }

    pub(super) fn add(
        &mut self,
        dwarf: &Dwarf<'_>,
        unit: &Unit<'_>,
        layout: &Layout,
    ) -> gimli::Result<()> {
        let Some(program) = unit.line_program.clone() else {
            return Ok(());
        };
        // The files of this unit's program, by its own numbers.
        let mut files: HashMap<u64, usize> = HashMap::new();
        let mut rows = program.rows();
        // Where the sequence being read starts, in the code and in `rows`.
        let mut open: Option<(u64, usize)> = None;
        while let Some((header, row)) = rows.next_row()? {
            let address = row.address();
            if row.end_sequence() {
                if let Some((start, first)) = open.take() {
                    if layout.is_code(start) && self.rows.len() > first {
                        self.sequences.push(Sequence {
                            start,
                            end: address,
                            rows: first..self.rows.len(),
                        });
                    } else {
                        self.rows.truncate(first);
                    }
                }
                continue;
            }
            let (start, first) = *open.get_or_insert((address, self.rows.len()));
            if row.prologue_end() && layout.is_code(start) {
                self.prologues.push(address);
            }
            // 0 stands for none.
            let line = row.line().map_or(Ok(0), |line| u32::try_from(line.get()));
            let Ok(line) = line else {
                continue;
            };
            let file = match files.get(&row.file_index()) {
                Some(file) => *file,
                None => {
                    let path = path_of(dwarf, unit, header, row.file_index())?;
                    let file = self.intern(path);
                    files.insert(row.file_index(), file);
                    file
                }
            };
            let mut held = Row {
                address,
                line,
                file,
                statement: row.is_stmt(),
            };
            // Of the rows at one address the last says what the code there is.
            match self.rows.get_mut(first..).and_then(<[Row]>::last_mut) {
                // A numbered one at the same address says more.
                Some(last) if last.address == address && line == 0 && last.line != 0 => {}
                Some(last) if last.address == address => {
                    held.statement |= last.statement && (last.line, last.file) == (line, file);
                    *last = held;
                }
                _ => self.rows.push(held),
            }
        }
        // A program that ends inside a sequence says nothing of where it ends.
        if let Some((_, first)) = open {
            self.rows.truncate(first);
        }
        Ok(())
    }

    pub(super) fn finish(&mut self) {
        self.sequences.sort_unstable_by_key(|held| held.start);
        self.prologues.sort_unstable();
    }

    /// The rows of the sequence that holds `address`, up to the one that says
    /// what the code there is.
    fn rows_to(&self, address: u64) -> Option<&[Row]> {
        let after = self.sequences.partition_point(|held| held.start <= address);
        let sequence = self.sequences.get(after.checked_sub(1)?)?;
        if address >= sequence.end {
            return None;
        }
        let rows = self.rows.get(sequence.rows.clone())?;
        rows.get(..rows.partition_point(|row| row.address <= address))
    }

    fn at(&self, address: u64) -> Option<(&str, u32)> {
        let mut rows = self.rows_to(address)?.iter().rev();
        let row = rows.find(|row| row.line != 0)?;
        Some((self.files.get(row.file)?, row.line))
    }

    /// Whether the compiler gives the code at `address` no line.
    pub(super) fn is_unnumbered(&self, address: u64) -> bool {
        let rows = self.rows_to(address);
        rows.and_then(<[Row]>::last)
            .is_some_and(|row| row.line == 0)
    }

    fn address_of(&self, file: &str, line: u32) -> Option<u64> {
        if file.is_empty() {
            return None;
        }
        let ends = |held: &String| Path::new(held).ends_with(file);
        let named: Vec<bool> = self.files.iter().map(ends).collect();
        let kept = self.sequences.iter();
        let rows = kept.filter_map(|held| self.rows.get(held.rows.clone()));
        rows.flatten()
            .filter(|row| row.statement && row.line == line)
            .filter(|row| named.get(row.file) == Some(&true))
            .map(|row| row.address)
            .min()
    }

    /// Where the first prologue that ends inside `code` does.
    pub(super) fn prologue_end(&self, code: Range<u64>) -> Option<u64> {
        let from = self.prologues.partition_point(|held| *held < code.start);
        let found = self.prologues.get(from).copied();
        found.filter(|held| *held < code.end)
    }
}

impl Target {
    /// The source file and line the code at `address` belongs to.
    pub fn line_at(&self, address: u64) -> io::Result<Option<(String, u32)>> {
        let mut held = self.indexed(address);
        let found = held.find_map(|(symbols, at)| symbols.lines.at(at));
        Ok(found.map(|(file, line)| (String::from(file), line)))
    }

    /// The lowest address of a statement on exactly this line, in a file whose
    /// path ends in the whole names of `file`.
    pub fn address_of(&self, file: &str, line: u32) -> io::Result<Option<u64>> {
        let held = self.symbols.iter();
        let found = held.filter_map(|(base, symbols)| {
            let address = symbols.lines.address_of(file, line)?;
            Some(base.wrapping_add(address))
        });
        Ok(found.min())
    }
}
