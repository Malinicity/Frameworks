//! Functions and statics by name and address. A name is the path of the entry
//! through the namespaces and types it is inside of, such as
//! `crate::module::ITEM`.

use super::super::Target;
use super::{Dwarf, Entry, Layout, Unit, original, referred};
use gimli::{AttributeValue, DebugInfoOffset, Operation, UnitOffset};
use std::collections::HashMap;
use std::io;
use std::ops::Range;

/// How far an entry is followed to the one that names it.
const HOPS: usize = 8;

/// The code of one function, and where its entry is.
pub(super) struct Function {
    pub(super) code: Range<u64>,
    pub(super) unit: DebugInfoOffset,
    pub(super) entry: UnitOffset,
    name: Option<String>,
}

#[derive(Default)]
pub(super) struct Names {
    /// Sorted by where their code starts.
    functions: Vec<Function>,
    /// Where each static and function is, by its path.
    addresses: HashMap<String, u64>,
}

impl Names {
    pub(super) fn function_at(&self, address: u64) -> Option<&Function> {
        let after = self
            .functions
            .partition_point(|held| held.code.start <= address);
        let found = self.functions.get(after.checked_sub(1)?)?;
        found.code.contains(&address).then_some(found)
    }
}

/// What an entry says of its path: the path itself, or the entry that has it.
enum Named {
    Path(String),
    Same(usize),
}

/// The names of a file while its units are read. An entry may be named by one
/// of a unit that is read later.
#[derive(Default)]
pub(super) struct Gathering {
    /// By the place of each entry in the debug information.
    named: HashMap<usize, Named>,
    functions: Vec<(usize, Function)>,
    statics: Vec<(usize, u64)>,
}

/// Where the variable of `entry` is, when it stays in one place.
fn static_address(
    dwarf: &Dwarf<'_>,
    unit: &Unit<'_>,
    entry: &Entry<'_>,
) -> gimli::Result<Option<u64>> {
    let Some(AttributeValue::Exprloc(expression)) = entry.attr_value(gimli::DW_AT_location) else {
        return Ok(None);
    };
    let mut operations = expression.operations(unit.encoding());
    let mut address = match operations.next()? {
        Some(Operation::Address { address }) => address,
        Some(Operation::AddressIndex { index }) => dwarf.address(unit, index)?,
        _ => return Ok(None),
    };
    match operations.next()? {
        None => {}
        Some(Operation::PlusConstant { value }) => {
            address = address.wrapping_add(value);
            if operations.next()?.is_some() {
                return Ok(None);
            }
        }
        // Such as the address of a variable of each thread.
        Some(_) => return Ok(None),
    }
    Ok(Some(address))
}

impl Gathering {
    pub(super) fn add(
        &mut self,
        dwarf: &Dwarf<'_>,
        unit: &Unit<'_>,
        layout: &Layout,
    ) -> gimli::Result<()> {
        let Some(start) = unit.header.debug_info_offset() else {
            return Ok(());
        };
        // The path of the entries around the one being read, and for each of
        // them its depth and the length of the path before it.
        let mut path = String::new();
        let mut around: Vec<(isize, usize)> = Vec::new();
        let mut entries = unit.entries();
        while let Some(entry) = entries.next_dfs()? {
            while let Some((depth, length)) = around.last().copied()
                && depth >= entry.depth()
            {
                path.truncate(length);
                around.pop();
            }
            let tag = entry.tag();
            let holds_names = matches!(
                tag,
                gimli::DW_TAG_namespace
                    | gimli::DW_TAG_structure_type
                    | gimli::DW_TAG_union_type
                    | gimli::DW_TAG_enumeration_type
                    | gimli::DW_TAG_subprogram
            );
            let mut address = None;
            if tag == gimli::DW_TAG_variable {
                address = static_address(dwarf, unit, entry)?.filter(|held| layout.is_data(*held));
                // Locals are neither: they are read when a frame is.
                if address.is_none() && entry.attr(gimli::DW_AT_declaration).is_none() {
                    continue;
                }
            } else if !holds_names {
                continue;
            }
            let own = match entry.attr_value(gimli::DW_AT_name) {
                Some(value) => Some(dwarf.attr_string(unit, value)?.to_string_lossy()),
                None => None,
            };
            let full = own.as_deref().map(|own| match path.is_empty() {
                true => String::from(own),
                false => [&path, "::", own].concat(),
            });
            if holds_names && let Some(full) = &full {
                around.push((entry.depth(), path.len()));
                path.clone_from(full);
            }
            if !matches!(tag, gimli::DW_TAG_subprogram | gimli::DW_TAG_variable) {
                continue;
            }
            let Some(at) = start.0.checked_add(entry.offset().0) else {
                continue;
            };
            let named = full.map(Named::Path);
            if let Some(named) = named.or_else(|| original(unit, entry).map(Named::Same)) {
                self.named.insert(at, named);
            }
            if let Some(address) = address {
                self.statics.push((at, address));
            }
            if tag == gimli::DW_TAG_subprogram {
                self.add_code(dwarf, unit, start, entry, layout)?;
            }
        }
        Ok(())
    }

    fn add_code<'a>(
        &mut self,
        dwarf: &Dwarf<'a>,
        unit: &Unit<'a>,
        start: DebugInfoOffset,
        entry: &Entry<'a>,
        layout: &Layout,
    ) -> gimli::Result<()> {
        let Some(at) = referred(unit, AttributeValue::UnitRef(entry.offset())) else {
            return Ok(());
        };
        let mut ranges = dwarf.die_ranges(unit, entry)?;
        while let Some(range) = ranges.next()? {
            if range.begin < range.end && layout.is_code(range.begin) {
                let function = Function {
                    code: range.begin..range.end,
                    unit: start,
                    entry: entry.offset(),
                    name: None,
                };
                self.functions.push((at, function));
            }
        }
        Ok(())
    }

    fn path(&self, mut at: usize) -> Option<&str> {
        for _ in 0..HOPS {
            match self.named.get(&at)? {
                Named::Path(path) => return Some(path),
                Named::Same(other) => at = *other,
            }
        }
        None
    }

    pub(super) fn finish(mut self) -> Names {
        let mut names = Names::default();
        for (at, address) in &self.statics {
            if let Some(path) = self.path(*at) {
                let held = names.addresses.entry(String::from(path));
                held.or_insert(*address);
            }
        }
        for (at, mut function) in std::mem::take(&mut self.functions) {
            function.name = self.path(at).map(String::from);
            if let Some(name) = &function.name {
                let held = names.addresses.entry(name.clone());
                held.or_insert(function.code.start);
            }
            names.functions.push(function);
        }
        names.functions.sort_unstable_by_key(|held| held.code.start);
        names
    }
}

impl Target {
    /// The name of the function that holds `address`.
    pub fn function_at(&self, address: u64) -> io::Result<Option<String>> {
        let mut held = self.indexed(address);
        Ok(held.find_map(|(symbols, at)| symbols.names.function_at(at)?.name.clone()))
    }

    /// Where the static or function at the path `name`, such as
    /// `crate::module::ITEM`, is.
    pub fn symbol_address(&self, name: &str) -> io::Result<Option<u64>> {
        let mut held = self.symbols.iter();
        Ok(held.find_map(|(base, symbols)| {
            let address = symbols.names.addresses.get(name)?;
            Some(base.wrapping_add(*address))
        }))
    }
}
