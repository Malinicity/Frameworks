//! Parameters and locals of a frame.

use super::super::{Registers, Target};
use super::symbols::Function;
use super::{Dwarf, Entry, Slice, Symbols, Unit, dwarf_of, original, referred, unreadable};
use gimli::{AttributeValue, DebugInfoOffset, Expression, Operation, UnitOffset, X86_64};
use std::io;

/// How far an entry or a type is followed to what says the rest of it.
const HOPS: usize = 16;

/// Run `read` on the entry at `at` of the debug information, in the unit that
/// holds it: `unit` or another.
fn entry_at<'a, T>(
    dwarf: &Dwarf<'a>,
    unit: &Unit<'a>,
    at: usize,
    read: impl FnOnce(&Unit<'a>, &Entry<'a>) -> gimli::Result<T>,
) -> gimli::Result<T> {
    let at = DebugInfoOffset(at);
    if let Some(offset) = at.to_unit_offset(&unit.header) {
        return read(unit, &unit.entry(offset)?);
    }
    let mut units = dwarf.units();
    while let Some(header) = units.next()? {
        if let Some(offset) = at.to_unit_offset(&header) {
            let other = dwarf.unit(header)?;
            return read(&other, &other.entry(offset)?);
        }
    }
    Err(gimli::Error::OffsetOutOfBounds(at.0 as u64))
}

/// What says which variable an entry is, and of what type.
#[derive(Default)]
struct Variable<'a> {
    name: Option<Slice<'a>>,
    kind: Option<usize>,
}

/// The name and type of `entry`, from itself or from the entries it is a
/// concrete form of.
fn variable<'a>(
    dwarf: &Dwarf<'a>,
    unit: &Unit<'a>,
    entry: &Entry<'a>,
    hops: usize,
) -> gimli::Result<Variable<'a>> {
    let mut held = Variable::default();
    if let Some(value) = entry.attr_value(gimli::DW_AT_name) {
        held.name = Some(dwarf.attr_string(unit, value)?);
    }
    let kind = entry.attr_value(gimli::DW_AT_type);
    held.kind = kind.and_then(|value| referred(unit, value));
    if (held.name.is_none() || held.kind.is_none())
        && hops > 0
        && let Some(at) = original(unit, entry)
    {
        let first = entry_at(dwarf, unit, at, |unit, entry| {
            variable(dwarf, unit, entry, hops - 1)
        })?;
        held.name = held.name.or(first.name);
        held.kind = held.kind.or(first.kind);
    }
    Ok(held)
}

/// The size in bytes of the type at `at`.
fn size_of(dwarf: &Dwarf<'_>, unit: &Unit<'_>, mut at: usize) -> gimli::Result<Option<u64>> {
    enum Told {
        Size(u64),
        As(usize),
        Nothing,
    }
    for _ in 0..HOPS {
        let told = entry_at(dwarf, unit, at, |unit, entry| {
            let size = entry.attr_value(gimli::DW_AT_byte_size);
            if let Some(size) = size.and_then(|value| value.udata_value()) {
                return Ok(Told::Size(size));
            }
            Ok(match entry.tag() {
                gimli::DW_TAG_typedef
                | gimli::DW_TAG_const_type
                | gimli::DW_TAG_volatile_type
                | gimli::DW_TAG_restrict_type
                | gimli::DW_TAG_atomic_type => {
                    let kind = entry.attr_value(gimli::DW_AT_type);
                    let kind = kind.and_then(|value| referred(unit, value));
                    kind.map_or(Told::Nothing, Told::As)
                }
                gimli::DW_TAG_pointer_type
                | gimli::DW_TAG_reference_type
                | gimli::DW_TAG_rvalue_reference_type => {
                    Told::Size(u64::from(unit.encoding().address_size))
                }
                _ => Told::Nothing,
            })
        })?;
        match told {
            Told::Size(size) => return Ok(Some(size)),
            Told::As(next) => at = next,
            Told::Nothing => break,
        }
    }
    Ok(None)
}

/// Whether the code of the block `entry` holds `address`. A block that states
/// no code of its own holds all of what is around it.
pub(super) fn covers<'a>(
    dwarf: &Dwarf<'a>,
    unit: &Unit<'a>,
    entry: &Entry<'a>,
    address: u64,
) -> gimli::Result<bool> {
    let stated = [gimli::DW_AT_low_pc, gimli::DW_AT_ranges];
    if stated.iter().all(|name| entry.attr(*name).is_none()) {
        return Ok(true);
    }
    let mut ranges = dwarf.die_ranges(unit, entry)?;
    while let Some(range) = ranges.next()? {
        if (range.begin..range.end).contains(&address) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The entry that declares `name` for the code at `address`: that of the
/// innermost block around it, and in one block the last.
fn declaring<'a>(
    dwarf: &Dwarf<'a>,
    unit: &Unit<'a>,
    function: UnitOffset,
    address: u64,
    name: &str,
) -> gimli::Result<Option<UnitOffset>> {
    let mut entries = unit.entries_at_offset(function)?;
    let Some(top) = entries.next_dfs()?.map(Entry::depth) else {
        return Ok(None);
    };
    let mut skipped: Option<isize> = None;
    let mut found: Option<(isize, UnitOffset)> = None;
    while let Some(entry) = entries.next_dfs()? {
        let depth = entry.depth();
        if depth <= top {
            break;
        }
        if skipped.is_some_and(|skipped| depth > skipped) {
            continue;
        }
        skipped = None;
        match entry.tag() {
            gimli::DW_TAG_formal_parameter | gimli::DW_TAG_variable => {
                let held = variable(dwarf, unit, entry, HOPS)?;
                let named = held
                    .name
                    .is_some_and(|held| held.slice() == name.as_bytes());
                if named && found.is_none_or(|(deepest, _)| depth >= deepest) {
                    found = Some((depth, entry.offset()));
                }
            }
            gimli::DW_TAG_lexical_block if covers(dwarf, unit, entry, address)? => {}
            // Blocks elsewhere, and functions inlined or nested here, whose
            // names are not those of this frame.
            _ => skipped = Some(depth),
        }
    }
    Ok(found.map(|(_, at)| at))
}

/// The one operation of the expression, when it is one.
fn alone<'a>(
    unit: &Unit<'a>,
    value: Option<AttributeValue<Slice<'a>>>,
) -> gimli::Result<Option<Operation<Slice<'a>>>> {
    let Some(AttributeValue::Exprloc(Expression(bytes))) = value else {
        return Ok(None);
    };
    let mut operations = Expression(bytes).operations(unit.encoding());
    let first = operations.next()?;
    Ok(match operations.next()? {
        None => first,
        Some(_) => None,
    })
}

/// What the register a location counts from holds, when it is one kept.
fn based(registers: &Registers, register: gimli::Register) -> Option<u64> {
    match register {
        X86_64::RBP => Some(registers.rbp),
        X86_64::RSP => Some(registers.rsp),
        _ => None,
    }
}

/// Where the frame of the registers begins on the stack, as its unwinding
/// table counts it.
type CallFrame<'a> = &'a dyn Fn() -> Option<u64>;

/// The frame base of the function.
fn frame_base(
    unit: &Unit<'_>,
    function: &Entry<'_>,
    registers: &Registers,
    call_frame: CallFrame<'_>,
) -> gimli::Result<Option<u64>> {
    let value = function.attr_value(gimli::DW_AT_frame_base);
    Ok(match alone(unit, value)? {
        Some(Operation::Register { register }) => based(registers, register),
        Some(Operation::RegisterOffset {
            register, offset, ..
        }) => based(registers, register).map(|held| held.wrapping_add_signed(offset)),
        Some(Operation::CallFrameCFA) => call_frame(),
        _ => None,
    })
}

impl Symbols {
    /// `Target::local`, for the code at `address` of this file.
    fn local(
        &self,
        registers: &Registers,
        address: u64,
        name: &str,
        size: u64,
        call_frame: CallFrame<'_>,
    ) -> gimli::Result<Option<u64>> {
        let Some(function) = self.names.function_at(address) else {
            return Ok(None);
        };
        // Until the prologue is over nothing is where it is said to be.
        let prologue = self.lines.prologue_end(function.code.clone());
        if prologue.is_some_and(|end| address < end) {
            return Ok(None);
        }
        let dwarf = dwarf_of(&self.sections);
        let header = dwarf.debug_info.header_from_offset(function.unit)?;
        let unit = dwarf.unit(header)?;
        let frame = (registers, address, call_frame);
        place(&dwarf, &unit, function, frame, (name, size))
    }
}

fn place<'a>(
    dwarf: &Dwarf<'a>,
    unit: &Unit<'a>,
    function: &Function,
    (registers, address, call_frame): (&Registers, u64, CallFrame<'_>),
    (name, size): (&str, u64),
) -> gimli::Result<Option<u64>> {
    let Some(found) = declaring(dwarf, unit, function.entry, address, name)? else {
        return Ok(None);
    };
    let entry = unit.entry(found)?;
    let kind = variable(dwarf, unit, &entry, HOPS)?.kind;
    let Some(kind) = kind else {
        return Ok(None);
    };
    if size_of(dwarf, unit, kind)? != Some(size) {
        return Ok(None);
    }
    let location = entry.attr_value(gimli::DW_AT_location);
    Ok(match alone(unit, location)? {
        Some(Operation::FrameOffset { offset }) => {
            let function = unit.entry(function.entry)?;
            let base = frame_base(unit, &function, registers, call_frame)?;
            base.map(|base| base.wrapping_add_signed(offset))
        }
        Some(Operation::RegisterOffset {
            register, offset, ..
        }) => based(registers, register).map(|held| held.wrapping_add_signed(offset)),
        // Kept in a register, moved about or gone.
        _ => None,
    })
}

impl Target {
    /// The address of the parameter or local `name` of `size` bytes, of the
    /// frame of `registers` in the module at `base`. `None` when the frame
    /// keeps no such value in memory, or one of another size.
    pub fn local(
        &self,
        registers: &Registers,
        base: u64,
        name: &str,
        size: u64,
    ) -> io::Result<Option<u64>> {
        let Some(symbols) = self.symbols.get(&base) else {
            let why = "read a local: no symbols are loaded for the module";
            return Err(io::Error::new(io::ErrorKind::NotFound, why));
        };
        let Some(address) = registers.rip.checked_sub(base) else {
            return Ok(None);
        };
        // One that cannot be told leaves the value unavailable.
        let call_frame = || self.frame_of(registers).ok().flatten();
        let found = symbols.local(registers, address, name, size, &call_frame);
        found.map_err(unreadable)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{EventKind, Registers, Target, fixtures};

    type Outcome = Result<(), Box<dyn std::error::Error>>;

    /// Run the one thread to `address` and hold it there.
    fn stop_at(
        target: &mut Target,
        held: &mut super::super::super::Event,
        address: u64,
    ) -> Outcome {
        let mut covered = [0u8];
        target.read(address, &mut covered)?;
        target.write(address, &[0xcc])?;
        target.resume(held, true)?;
        loop {
            *held = fixtures::next(target)?;
            match held.kind {
                EventKind::Trap { address: at } if at == address => break,
                EventKind::Exited(_) => return Err("it ended before the line".into()),
                _ => target.resume(held, true)?,
            }
        }
        target.write(address, &covered)?;
        Ok(target.jump(held.thread, address)?)
    }

    fn word(target: &Target, address: u64) -> std::io::Result<u64> {
        let mut held = [0u8; 8];
        target.read(address, &mut held)?;
        Ok(u64::from_le_bytes(held))
    }

    #[test]
    fn parameters_and_lets_are_read_by_the_block_they_are_in() -> Outcome {
        let program = std::env::current_exe()?;
        let mut target = Target::spawn(&fixtures::debugged(fixtures::NAMED_VALUES)?)?;
        let mut held = fixtures::next(&mut target)?;
        let base = fixtures::mapped_at(&target.id()?.to_string(), &program)?;
        target.load_symbols(base, &program)?;
        let read = |target: &Target, regs: &Registers, name, size| -> std::io::Result<_> {
            let Some(address) = target.local(regs, base, name, size)? else {
                return Ok(None);
            };
            let mut value = word(target, address)?;
            if size == 4 {
                value &= u64::from(u32::MAX);
            }
            Ok(Some(value))
        };

        // At its entry the callee has run nothing: its caller's frame is as it
        // was at the call, with the return address on top of the stack.
        let entry = target.symbol_address("debugger::sys::fixtures::inner")?;
        stop_at(&mut target, &mut held, entry.ok_or("no address")?)?;
        let callee = target.registers(held.thread)?;
        assert_eq!(read(&target, &callee, "p0", 8)?, None, "in the prologue");
        let caller = Registers {
            rip: word(&target, callee.rsp)? - 1,
            rsp: callee.rsp + 8,
            rbp: callee.rbp,
        };
        let name = target.function_at(caller.rip)?;
        assert_eq!(name.as_deref(), Some("debugger::sys::fixtures::outer"));
        assert_eq!(read(&target, &caller, "p0", 8)?, Some(7));
        assert_eq!(read(&target, &caller, "held", 8)?, Some(17));

        // The line, and what `p0`, `doubled` and `small` read at it.
        let cases = [
            (4, Some(17), None, None),
            (5, Some(17), Some(34), None),
            (7, Some(17), Some(35), Some(34)),
        ];
        for (line, p0, doubled, small) in cases {
            let line = fixtures::INNER + line;
            let address = target.address_of("sys/fixtures.rs", line)?;
            let address = address.ok_or("the line holds no code")?;
            stop_at(&mut target, &mut held, address)?;
            let regs = target.registers(held.thread)?;
            let place = target.line_at(regs.rip)?.ok_or("no line")?;
            assert!(place.0.ends_with("/src/sys/fixtures.rs"), "{place:?}");
            assert_eq!(place.1, line);
            assert_eq!(read(&target, &regs, "p0", 8)?, p0, "{line}");
            assert_eq!(read(&target, &regs, "doubled", 8)?, doubled, "{line}");
            assert_eq!(read(&target, &regs, "small", 4)?, small, "{line}");
            assert_eq!(read(&target, &regs, "small", 8)?, None, "{line}");
            assert_eq!(read(&target, &regs, "nobody", 8)?, None, "{line}");
        }
        let regs = target.registers(held.thread)?;
        assert!(target.local(&regs, base + 1, "p0", 8).is_err());
        Ok(())
    }
}
