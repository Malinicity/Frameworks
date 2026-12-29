//! Walking a thread's stack with `dbghelp`, which needs every module the stack
//! passes through registered with it. The safety contract of the parent module
//! applies.

use super::{
    Context, Handle, RBP_AT, RSP_AT, Registers, alone, get64, handle, registers, wide, with_context,
};
use std::ffi::c_void;
use std::io;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Address {
    offset: u64,
    segment: u16,
    mode: u32,
}

/// `STACKFRAME64`: the addresses the walk fills, and what it keeps for itself.
#[repr(C)]
#[derive(Default)]
struct Walk {
    pc: Address,
    ret: Address,
    frame: Address,
    stack: Address,
    backing: Address,
    own: [u64; 23],
}

const FLAT: u32 = 3;
const AMD64: u32 = 0x8664;

impl Walk {
    fn at(regs: &Registers) -> Self {
        let flat = |offset| Address {
            offset,
            segment: 0,
            mode: FLAT,
        };
        Self {
            pc: flat(regs.rip),
            frame: flat(regs.rbp),
            stack: flat(regs.rsp),
            ..Self::default()
        }
    }
}

#[link(name = "dbghelp")]
unsafe extern "system" {
    fn StackWalk64(
        machine: u32,
        process: Handle,
        thread: Handle,
        frame: *mut Walk,
        context: *mut c_void,
        read: *const c_void,
        table: unsafe extern "system" fn(Handle, u64) -> *mut c_void,
        base: unsafe extern "system" fn(Handle, u64) -> u64,
        translate: *const c_void,
    ) -> i32;
    fn SymFunctionTableAccess64(process: Handle, address: u64) -> *mut c_void;
    fn SymGetModuleBase64(process: Handle, address: u64) -> u64;
}

/// The next frame outwards, from the registers `context` holds; it is changed
/// as the walk goes. `false` when there is none.
fn walk(process: usize, frame: &mut Walk, context: &mut Context) -> bool {
    let _alone = alone();
    // SAFETY: `frame` and `context` are live and of the documented sizes; the
    // callbacks are dbghelp's own, and the thread handle is only passed back to
    // callbacks that are not given.
    let status = unsafe {
        StackWalk64(
            AMD64,
            handle(process),
            std::ptr::null_mut(),
            frame,
            (&raw mut *context).cast(),
            std::ptr::null(),
            SymFunctionTableAccess64,
            SymGetModuleBase64,
            std::ptr::null(),
        )
    };
    status != 0 && frame.pc.offset != 0
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> Handle;
    fn GetProcAddress(module: Handle, name: *const u8) -> Handle;
}

/// Whether `address` is in the function through which the system hands an
/// exception to the handlers of a process: the frame outside it was
/// interrupted, not called from. The system maps its own library at one
/// address in every process.
fn dispatching(process: usize, address: u64) -> bool {
    let library = wide("ntdll.dll");
    // SAFETY: both names end in zero, and the library is always loaded.
    let dispatcher = unsafe {
        let module = GetModuleHandleW(library.as_ptr());
        GetProcAddress(module, c"KiUserExceptionDispatcher".as_ptr().cast())
    };
    let _alone = alone();
    // SAFETY: plain integers; what is returned is a `RUNTIME_FUNCTION` that
    // begins with where its function starts, read while the lock is held.
    let start = unsafe {
        let entry = SymFunctionTableAccess64(handle(process), address).cast::<u32>();
        let base = SymGetModuleBase64(handle(process), address);
        entry.as_ref().map(|begin| base + u64::from(*begin))
    };
    !dispatcher.is_null() && start == Some(dispatcher as u64)
}

/// The base of the loaded module that holds `address`, or 0.
pub fn module_of(process: usize, address: u64) -> u64 {
    let _alone = alone();
    // SAFETY: plain integers.
    unsafe { SymGetModuleBase64(handle(process), address) }
}

/// How far out a stack is walked at most.
const DEPTH: usize = 256;

/// One frame of a walked stack.
pub struct Walked {
    pub registers: Registers,
    /// Whether `rip` is where a call returns to, not where the thread stands.
    pub returns: bool,
}

/// The frames of `thread` whose code is in the module at `base`, innermost
/// first.
pub fn stack(process: usize, thread: u32, base: u64) -> io::Result<Vec<Walked>> {
    let mut found = Vec::new();
    let first = registers(thread)?;
    with_context(thread, |context| {
        let mut held = Walk::at(&first);
        let mut inner = None;
        for _ in 0..DEPTH {
            if !walk(process, &mut held, context) {
                break;
            }
            // The context now holds the registers of the frame found.
            let rip = held.pc.offset;
            // The innermost frame of all is where the thread stands, and one an
            // exception interrupted is where it raised.
            let returns = inner.is_some_and(|inner| !dispatching(process, inner));
            inner = Some(rip);
            if module_of(process, rip.saturating_sub(u64::from(returns))) == base {
                let registers = Registers {
                    rip,
                    rsp: get64(context, RSP_AT),
                    rbp: get64(context, RBP_AT),
                    eflags: first.eflags,
                };
                found.push(Walked { registers, returns });
            }
        }
        // Only a copy was walked: nothing is written back to the thread.
        None::<()>
    })?;
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_walk_has_the_size_the_system_documents() {
        assert_eq!(std::mem::size_of::<Walk>(), 264);
    }
}
