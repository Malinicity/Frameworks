//! The code a step goes on through, for it is nowhere the step could end: that
//! the compiler gives no line, and that compiled in from another function.

use super::super::Target;
use super::lines::path_of;
use super::locals::covers;
use super::{Symbols, dwarf_of, unreadable};
use gimli::AttributeValue;
use std::io;

/// A source file and line.
type Place = (String, u32);

impl Symbols {
    /// The line that holds the code at `address` when that code was compiled
    /// in from another function: that of the call it stands for, the outermost
    /// one when they are inside one another.
    fn call_site(&self, address: u64) -> gimli::Result<Option<Place>> {
        let Some(function) = self.names.function_at(address) else {
            return Ok(None);
        };
        let dwarf = dwarf_of(&self.sections);
        let header = dwarf.debug_info.header_from_offset(function.unit)?;
        let unit = dwarf.unit(header)?;
        let Some(program) = &unit.line_program else {
            return Ok(None);
        };
        let mut entries = unit.entries_at_offset(function.entry)?;
        let Some(top) = entries.next_dfs()?.map(|entry| entry.depth()) else {
            return Ok(None);
        };
        while let Some(entry) = entries.next_dfs()? {
            if entry.depth() <= top {
                break;
            }
            if entry.tag() != gimli::DW_TAG_inlined_subroutine
                || !covers(&dwarf, &unit, entry, address)?
            {
                continue;
            }
            let file = match entry.attr_value(gimli::DW_AT_call_file) {
                Some(AttributeValue::FileIndex(file)) => Some(file),
                other => other.and_then(|value| value.udata_value()),
            };
            let line = entry.attr_value(gimli::DW_AT_call_line);
            let line = line.and_then(|value| value.udata_value());
            let (Some(file), Some(line)) = (file, line.and_then(|line| u32::try_from(line).ok()))
            else {
                return Ok(None);
            };
            let path = path_of(&dwarf, &unit, program.header(), file)?;
            return Ok(Some((path, line)));
        }
        Ok(None)
    }
}

impl Target {
    /// Whether the compiler gives the code at `address` no line;
    /// [`Target::line_at`] answers that of the code before it.
    pub fn is_unnumbered(&self, address: u64) -> io::Result<bool> {
        let mut held = self.indexed(address);
        Ok(held.any(|(symbols, at)| symbols.lines.is_unnumbered(at)))
    }

    /// The file and line of the call that the code at `address` was compiled
    /// in for, when it was.
    pub fn call_site(&self, address: u64) -> io::Result<Option<Place>> {
        let mut held = self.indexed(address);
        let found = held.find_map(|(symbols, at)| symbols.call_site(at).transpose());
        found.transpose().map_err(unreadable)
    }
}
