//! The calls a thread is inside of, from the unwinding tables each image keeps
//! in its own memory (`.eh_frame`), the system's vDSO included.
//!
//! A frame whose code has no table ends the walk: nothing is guessed from the
//! frame pointer.

use super::ptrace::{self, named};
use super::{Registers, Target, elf};
use gimli::{
    BaseAddresses, CfaRule, EhFrame, EhFrameHdr, Encoding, EvaluationResult, Expression,
    LittleEndian, Location, Pointer, Register, RegisterRule, UnwindContext, UnwindSection, Value,
    X86_64,
};
use std::io;
use std::rc::Rc;

/// How far out a stack is walked at most.
const DEPTH: usize = 256;
/// The general registers and the instruction pointer, by their DWARF numbers.
const REGISTERS: usize = 17;
/// How many operations one expression of a table may run.
const OPERATIONS: u32 = 1000;

/// The registers of one frame, where they are known.
type Values = [Option<u64>; REGISTERS];

type Slice<'a> = gimli::EndianSlice<'a, LittleEndian>;

/// One frame of a stack.
#[derive(Clone, Copy, Debug)]
pub struct Walked {
    pub registers: Registers,
    /// Whether the instruction pointer is an address to return to, so the
    /// frame is still at the call before it.
    pub returns: bool,
}

/// The unwinding tables of one image, as the process holds them.
pub(super) struct Tables {
    /// What is added to the addresses the file of the image states.
    bias: u64,
    segments: elf::Segments,
    /// The index and the tables, each with the address it is at.
    index: (u64, Vec<u8>),
    frames: (u64, Vec<u8>),
}

fn unreadable(error: gimli::Error) -> io::Error {
    let why = ["read the unwinding tables: ", &error.to_string()].concat();
    io::Error::new(io::ErrorKind::InvalidData, why)
}

fn value(values: &Values, register: Register) -> Option<u64> {
    values.get(usize::from(register.0)).copied().flatten()
}

fn set(values: &mut Values, register: Register, value: Option<u64>) {
    if let Some(held) = values.get_mut(usize::from(register.0)) {
        *held = value;
    }
}

/// The registers of `values` that a frame is told by. An instruction and a
/// stack pointer are needed; a frame pointer that is lost is 0.
fn told(values: &Values) -> Option<Registers> {
    let mut registers = Registers {
        rip: value(values, X86_64::RA)?,
        rsp: value(values, X86_64::RSP)?,
        rbp: 0,
    };
    if let Some(held) = value(values, X86_64::RBP) {
        registers.rbp = held;
    }
    Some(registers)
}

fn all(held: &libc::user_regs_struct) -> Values {
    [
        held.rax, held.rdx, held.rcx, held.rbx, held.rsi, held.rdi, held.rbp, held.rsp, held.r8,
        held.r9, held.r10, held.r11, held.r12, held.r13, held.r14, held.r15, held.rip,
    ]
    .map(Some)
}

impl Target {
    fn word(&self, address: u64, size: u8) -> Option<u64> {
        let mut word = [0u8; 8];
        let into = word.get_mut(..usize::from(size))?;
        self.read(address, into).ok()?;
        Some(u64::from_le_bytes(word))
    }

    /// What an expression of a table comes to for the frame of `values`, with
    /// `first` on its stack at the start.
    fn evaluate(
        &self,
        expression: Expression<Slice<'_>>,
        encoding: Encoding,
        values: &Values,
        first: Option<u64>,
    ) -> gimli::Result<Option<u64>> {
        let mut evaluation = expression.evaluation(encoding);
        if let Some(first) = first {
            evaluation.set_initial_value(first);
        }
        evaluation.set_max_iterations(OPERATIONS);
        let mut state = evaluation.evaluate()?;
        loop {
            state = match state {
                EvaluationResult::Complete => break,
                EvaluationResult::RequiresRegister { register, .. } => {
                    let Some(held) = value(values, register) else {
                        return Ok(None);
                    };
                    evaluation.resume_with_register(Value::Generic(held))?
                }
                EvaluationResult::RequiresMemory { address, size, .. } => {
                    let Some(held) = self.word(address, size) else {
                        return Ok(None);
                    };
                    evaluation.resume_with_memory(Value::Generic(held))?
                }
                _ => return Ok(None),
            };
        }
        let piece = evaluation.as_result().first();
        Ok(piece.and_then(|piece| match piece.location {
            Location::Address { address } => Some(address),
            _ => None,
        }))
    }

    /// The registers of the caller of the frame of `values`, which is at the
    /// code at `code`, and whether the frame is that of a signal's return.
    /// `None` when the tables do not say.
    fn caller(
        &self,
        tables: &Tables,
        values: &Values,
        code: u64,
    ) -> gimli::Result<Option<(Values, bool)>> {
        let bases = BaseAddresses::default()
            .set_eh_frame_hdr(tables.index.0)
            .set_eh_frame(tables.frames.0);
        let mut section = EhFrame::new(&tables.frames.1, LittleEndian);
        section.set_address_size(8);
        let index = EhFrameHdr::new(&tables.index.1, LittleEndian).parse(&bases, 8)?;
        let found = match index.table() {
            Some(table) => table.fde_for_address(&section, &bases, code, EhFrame::cie_from_offset),
            None => section.fde_for_address(&bases, code, EhFrame::cie_from_offset),
        };
        let entry = match found {
            Ok(entry) => entry,
            Err(gimli::Error::NoUnwindInfoForAddress) => return Ok(None),
            Err(error) => return Err(error),
        };
        let encoding = entry.cie().encoding();
        let mut context = UnwindContext::new();
        let row = entry.unwind_info_for_address(&section, &bases, &mut context, code)?;
        let frame = match row.cfa() {
            CfaRule::RegisterAndOffset { register, offset } => {
                value(values, *register).map(|held| held.wrapping_add_signed(*offset))
            }
            CfaRule::Expression(held) => {
                self.evaluate(held.get(&section)?, encoding, values, None)?
            }
        };
        let Some(frame) = frame else {
            return Ok(None);
        };
        // What a table says nothing of is as it was; the stack was where the
        // frame begins.
        let mut caller = *values;
        set(&mut caller, X86_64::RSP, Some(frame));
        let returns_in = entry.cie().return_address_register();
        // Without a rule for it there is no caller.
        if matches!(
            row.register(returns_in),
            None | Some(RegisterRule::Undefined)
        ) {
            return Ok(None);
        }
        for (register, rule) in row.registers() {
            let held = match rule {
                RegisterRule::SameValue => value(values, *register),
                RegisterRule::Offset(offset) => self.word(frame.wrapping_add_signed(*offset), 8),
                RegisterRule::ValOffset(offset) => Some(frame.wrapping_add_signed(*offset)),
                RegisterRule::Register(other) => value(values, *other),
                RegisterRule::Expression(held) => {
                    let expression = held.get(&section)?;
                    let at = self.evaluate(expression, encoding, values, Some(frame))?;
                    at.and_then(|at| self.word(at, 8))
                }
                RegisterRule::ValExpression(held) => {
                    let expression = held.get(&section)?;
                    self.evaluate(expression, encoding, values, Some(frame))?
                }
                RegisterRule::Constant(held) => Some(*held),
                _ => None,
            };
            set(&mut caller, *register, held);
        }
        let returned = value(&caller, returns_in);
        set(&mut caller, X86_64::RA, returned);
        Ok(Some((caller, entry.is_signal_trampoline())))
    }

    /// Read the tables of the image whose file starts at `start`; `None` when
    /// it keeps none that can be found.
    fn read_tables(&self, start: u64) -> io::Result<Option<Tables>> {
        let Some(segments) = elf::segments(start, |at, into| self.read(at, into)) else {
            return Ok(None);
        };
        let (Some(lowest), Some(index)) = (segments.lowest(), segments.eh_frame_hdr.clone()) else {
            return Ok(None);
        };
        let bias = start.wrapping_sub(lowest & !0xfff);
        let bytes = |span: std::ops::Range<u64>| -> io::Result<Vec<u8>> {
            let size = usize::try_from(span.end.saturating_sub(span.start));
            let mut held = vec![0; size.map_err(io::Error::other)?];
            self.read(span.start.wrapping_add(bias), &mut held)
                .map_err(|error| named("read the unwinding tables", &error))?;
            Ok(held)
        };
        let at = index.start.wrapping_add(bias);
        let index = bytes(index)?;
        let bases = BaseAddresses::default().set_eh_frame_hdr(at);
        let parsed = EhFrameHdr::new(&index, LittleEndian).parse(&bases, 8);
        let Pointer::Direct(frames) = parsed.map_err(unreadable)?.eh_frame_ptr() else {
            return Ok(None);
        };
        let stated = frames.wrapping_sub(bias);
        let Some(end) = segments.end_of(stated) else {
            return Ok(None);
        };
        Ok(Some(Tables {
            bias,
            frames: (frames, bytes(stated..end)?),
            index: (at, index),
            segments,
        }))
    }

    /// The tables of the image whose file starts at `start`, read once.
    fn tables_at(&self, start: u64) -> io::Result<Option<Rc<Tables>>> {
        if let Some(held) = self.modules.tables.borrow().get(&start) {
            return Ok(held.clone());
        }
        let tables = self.read_tables(start)?.map(Rc::new);
        let mut held = self.modules.tables.borrow_mut();
        held.insert(start, tables.clone());
        Ok(tables)
    }

    /// The tables that may tell of the code at `address`.
    fn tables_for(&self, address: u64) -> io::Result<Option<Rc<Tables>>> {
        if let Some(start) = self.modules.start_of(address) {
            return self.tables_at(start);
        }
        // The system maps one image of its own, which is no file.
        let Some(start) = self.vdso()? else {
            return Ok(None);
        };
        let tables = self.tables_at(start)?;
        let holds = |held: &Rc<Tables>| held.segments.is_code(address.wrapping_sub(held.bias));
        Ok(tables.filter(holds))
    }

    /// Each frame of the stack that starts with `values`, innermost first.
    fn walk(&self, mut values: Values) -> io::Result<Vec<Walked>> {
        let mut found = Vec::new();
        let mut returns = false;
        while let Some(registers) = told(&values) {
            found.push(Walked { registers, returns });
            if found.len() >= DEPTH {
                break;
            }
            // The call is just before the address returned to.
            let code = registers.rip.wrapping_sub(u64::from(returns));
            let Some(tables) = self.tables_for(code)? else {
                break;
            };
            let Some((caller, signal)) = self.caller(&tables, &values, code).map_err(unreadable)?
            else {
                break;
            };
            // A stack grows down, so a caller's is above, unless a signal
            // moved to a stack of its own.
            let further = told(&caller)
                .is_some_and(|held| held.rip != 0 && (signal || held.rsp > registers.rsp));
            if !further {
                break;
            }
            (values, returns) = (caller, !signal);
        }
        Ok(found)
    }

    /// The registers of each frame of `thread`, innermost first. A caller's
    /// instruction pointer is the address it returns to.
    pub fn stack(&self, thread: u32) -> io::Result<Vec<Walked>> {
        if !self.threads.contains_key(&thread) {
            let why = "unwind a thread: there is no such thread";
            return Err(io::Error::new(io::ErrorKind::NotFound, why));
        }
        self.walk(all(&ptrace::registers(thread)?))
    }

    /// Where the frame of `registers` begins on the stack, when its tables
    /// count it from the stack or the frame pointer.
    pub(super) fn frame_of(&self, registers: &Registers) -> io::Result<Option<u64>> {
        let mut values: Values = [None; REGISTERS];
        set(&mut values, X86_64::RSP, Some(registers.rsp));
        set(&mut values, X86_64::RBP, Some(registers.rbp));
        set(&mut values, X86_64::RA, Some(registers.rip));
        let Some(tables) = self.tables_for(registers.rip)? else {
            return Ok(None);
        };
        let caller = self.caller(&tables, &values, registers.rip);
        let caller = caller.map_err(unreadable)?;
        Ok(caller.and_then(|(values, _)| value(&values, X86_64::RSP)))
    }
}

#[cfg(test)]
mod tests;
