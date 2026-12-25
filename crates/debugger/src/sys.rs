//! The operating-system boundary: Win32 debugging and `dbghelp` symbols.
//!
//! Safety contract. Every function here is safe to call: it takes plain
//! values, passes only pointers to its own locals or to buffers it owns and
//! sizes, never keeps a pointer past the call, and checks the status the
//! system returns. Handles are plain integers and are never closed here
//! except those the system hands over with an event (`close`). The one
//! assumption is the one every debugger makes: that the process handle and
//! thread ids passed in belong to a process this thread is debugging. A wrong
//! one makes the call fail with an error, not misbehave. Structure layouts
//! are the documented x86_64 ones; their sizes are asserted in tests.

use std::ffi::c_void;
use std::io;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

mod host;
pub use host::{free_bytes, processes};
mod symbols;
pub use symbols::{
    address_of, function_at, line_at, local, module_of, symbol_address, symbols_load,
    symbols_start, symbols_stop, symbols_unload,
};

/// `dbghelp` allows one caller at a time, whatever process each asks about, and
/// every session has a thread of its own. Each function of `symbols` holds this
/// for as long as it is inside the library or reads what the library owns.
static DBGHELP: Mutex<()> = Mutex::new(());

fn alone() -> MutexGuard<'static, ()> {
    // The lock guards no data, so one left by a thread that died is as good.
    match DBGHELP.lock() {
        Ok(held) => held,
        Err(left) => left.into_inner(),
    }
}

type Handle = *mut c_void;

const CONTEXT_FULL: u32 = 0x0010_0003;
const THREAD_ALL_ACCESS: u32 = 0x001f_ffff;
const DBG_CONTINUE: u32 = 0x0001_0002;
const DBG_NOT_HANDLED: u32 = 0x8001_0001;

/// One event of the debugged process, as the system reports it.
#[derive(Clone, Copy, Debug)]
pub struct Event {
    pub code: u32,
    pub process: u32,
    pub thread: u32,
    pub words: [u64; 20],
}

#[repr(C)]
struct RawEvent {
    code: u32,
    process: u32,
    thread: u32,
    words: [u64; 20],
}

/// The x86_64 `CONTEXT`: 1232 bytes, 16-byte aligned. Only the fields the
/// debugger changes are named, by offset.
#[repr(C, align(16))]
struct Context([u8; 1232]);

const FLAGS_AT: usize = 0x30;
const EFLAGS_AT: usize = 0x44;
const RSP_AT: usize = 0x98;
const RBP_AT: usize = 0xa0;
const RIP_AT: usize = 0xf8;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Registers {
    pub rip: u64,
    pub rsp: u64,
    pub rbp: u64,
    pub eflags: u32,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn WaitForDebugEvent(event: *mut RawEvent, milliseconds: u32) -> i32;
    fn ContinueDebugEvent(process: u32, thread: u32, status: u32) -> i32;
    fn ReadProcessMemory(
        process: Handle,
        address: *const c_void,
        buffer: *mut c_void,
        size: usize,
        done: *mut usize,
    ) -> i32;
    fn WriteProcessMemory(
        process: Handle,
        address: *mut c_void,
        buffer: *const c_void,
        size: usize,
        done: *mut usize,
    ) -> i32;
    fn FlushInstructionCache(process: Handle, address: *const c_void, size: usize) -> i32;
    fn OpenThread(access: u32, inherit: i32, id: u32) -> Handle;
    fn SuspendThread(thread: Handle) -> u32;
    fn ResumeThread(thread: Handle) -> u32;
    fn GetThreadContext(thread: Handle, context: *mut Context) -> i32;
    fn SetThreadContext(thread: Handle, context: *const Context) -> i32;
    fn DebugBreakProcess(process: Handle) -> i32;
    fn CloseHandle(handle: Handle) -> i32;
    fn GetFinalPathNameByHandleW(file: Handle, buffer: *mut u16, size: u32, flags: u32) -> u32;
}

fn handle(value: usize) -> Handle {
    value as Handle
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn checked(status: i32) -> io::Result<()> {
    match status {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

/// Wait up to `milliseconds` for the next event of the process this thread
/// is debugging.
pub fn wait(milliseconds: u32) -> Option<Event> {
    let mut raw = RawEvent {
        code: 0,
        process: 0,
        thread: 0,
        words: [0; 20],
    };
    // SAFETY: `raw` is a live, correctly sized DEBUG_EVENT for the call.
    let status = unsafe { WaitForDebugEvent(&raw mut raw, milliseconds) };
    (status != 0).then_some(Event {
        code: raw.code,
        process: raw.process,
        thread: raw.thread,
        words: raw.words,
    })
}

pub fn resume(process: u32, thread: u32, handled: bool) -> io::Result<()> {
    let status = if handled {
        DBG_CONTINUE
    } else {
        DBG_NOT_HANDLED
    };
    // SAFETY: plain integers; the system validates the ids.
    checked(unsafe { ContinueDebugEvent(process, thread, status) })
}

pub fn read(process: usize, address: u64, into: &mut [u8]) -> io::Result<()> {
    let mut done = 0usize;
    // SAFETY: `into` is a live buffer of the length passed; the remote
    // address is only ever read by the system, which validates it.
    let status = unsafe {
        ReadProcessMemory(
            handle(process),
            address as *const c_void,
            into.as_mut_ptr().cast(),
            into.len(),
            &raw mut done,
        )
    };
    checked(status)
}

/// Write `bytes` into the process and make the processor see them.
pub fn write(process: usize, address: u64, bytes: &[u8]) -> io::Result<()> {
    let mut done = 0usize;
    // SAFETY: `bytes` is a live buffer of the length passed; the system
    // validates the remote address and its protection.
    let status = unsafe {
        WriteProcessMemory(
            handle(process),
            address as *mut c_void,
            bytes.as_ptr().cast(),
            bytes.len(),
            &raw mut done,
        )
    };
    checked(status)?;
    // SAFETY: as above; only invalidates cached instructions.
    checked(unsafe {
        FlushInstructionCache(handle(process), address as *const c_void, bytes.len())
    })
}

pub fn interrupt(process: usize) -> io::Result<()> {
    // SAFETY: plain handle; the system validates it.
    checked(unsafe { DebugBreakProcess(handle(process)) })
}

pub fn close(file: usize) {
    // SAFETY: only called on handles the system handed over with an event.
    let _ = unsafe { CloseHandle(handle(file)) };
}

/// The path of an open file handle.
pub fn path_of(file: usize) -> Option<PathBuf> {
    let mut buffer = vec![0u16; 1024];
    // SAFETY: `buffer` is live with the length passed.
    let length = unsafe { GetFinalPathNameByHandleW(handle(file), buffer.as_mut_ptr(), 1024, 0) };
    let length = usize::try_from(length)
        .ok()
        .filter(|held| *held > 0 && *held < 1024)?;
    let text = String::from_utf16_lossy(buffer.get(..length)?);
    match text.strip_prefix(r"\\?\") {
        Some(plain) => Some(PathBuf::from(plain)),
        None => Some(PathBuf::from(text)),
    }
}

fn with_thread<T>(thread: u32, act: impl FnOnce(Handle) -> io::Result<T>) -> io::Result<T> {
    // SAFETY: plain integers; a null handle is checked below.
    let opened = unsafe { OpenThread(THREAD_ALL_ACCESS, 0, thread) };
    if opened.is_null() {
        return Err(io::Error::last_os_error());
    }
    let result = act(opened);
    // SAFETY: `opened` was returned by `OpenThread` above.
    let _ = unsafe { CloseHandle(opened) };
    result
}

/// Whether `change` was made to the suspend count of `thread`; a thread that
/// is ending refuses it, and runs none of its code again.
fn counted(thread: u32, change: unsafe extern "system" fn(Handle) -> u32) -> io::Result<bool> {
    const ACCESS_DENIED: i32 = 5;
    with_thread(thread, |opened| {
        // SAFETY: `opened` is a thread handle.
        if unsafe { change(opened) } != u32::MAX {
            return Ok(true);
        }
        let error = io::Error::last_os_error();
        match error.raw_os_error() {
            Some(ACCESS_DENIED) => Ok(false),
            _ => Err(error),
        }
    })
}

/// Keep `thread` from running, whether or not an event holds the process.
/// False when it is ending.
pub fn suspend(thread: u32) -> io::Result<bool> {
    counted(thread, SuspendThread)
}

/// Undo one `suspend`.
pub fn unsuspend(thread: u32) -> io::Result<()> {
    counted(thread, ResumeThread).map(|_| ())
}

fn with_context<T>(
    thread: u32,
    change: impl FnOnce(&mut Context) -> Option<T>,
) -> io::Result<Option<T>> {
    with_thread(thread, |opened| {
        let mut context = Context([0; 1232]);
        put32(&mut context, FLAGS_AT, CONTEXT_FULL);
        // SAFETY: `context` is a live, aligned CONTEXT; `opened` is a thread
        // handle.
        checked(unsafe { GetThreadContext(opened, &raw mut context) })?;
        let value = change(&mut context);
        if value.is_some() {
            // SAFETY: as above.
            checked(unsafe { SetThreadContext(opened, &raw const context) })?;
        }
        Ok(value)
    })
}

fn put32(context: &mut Context, at: usize, value: u32) {
    if let Some(slot) = context.0.get_mut(at..at + 4) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}

fn put64(context: &mut Context, at: usize, value: u64) {
    if let Some(slot) = context.0.get_mut(at..at + 8) {
        slot.copy_from_slice(&value.to_le_bytes());
    }
}

fn get64(context: &Context, at: usize) -> u64 {
    let bytes = context
        .0
        .get(at..at + 8)
        .and_then(|slot| slot.try_into().ok());
    bytes.map_or(0, u64::from_le_bytes)
}

fn get32(context: &Context, at: usize) -> u32 {
    let bytes = context
        .0
        .get(at..at + 4)
        .and_then(|slot| slot.try_into().ok());
    bytes.map_or(0, u32::from_le_bytes)
}

pub fn registers(thread: u32) -> io::Result<Registers> {
    let seen = with_context(thread, |context| {
        Some(Registers {
            rip: get64(context, RIP_AT),
            rsp: get64(context, RSP_AT),
            rbp: get64(context, RBP_AT),
            eflags: get32(context, EFLAGS_AT),
        })
    })?;
    seen.ok_or_else(|| io::Error::other("no registers"))
}

/// How far out a stack is walked at most.
const DEPTH: usize = 256;

/// The registers of each frame of `thread` whose code is in the module at
/// `base`, innermost first.
pub fn stack(process: usize, thread: u32, base: u64) -> io::Result<Vec<Registers>> {
    let mut found = Vec::new();
    let first = registers(thread)?;
    with_context(thread, |context| {
        let mut walk = symbols::Walk::at(&first);
        for _ in 0..DEPTH {
            let area = (&raw mut *context).cast();
            // The thread handle is only passed back to callbacks that are not given.
            if !symbols::walk(process, std::ptr::null_mut(), &mut walk, area) {
                break;
            }
            // The context now holds the registers of the frame found.
            let rip = walk.found();
            if module_of(process, rip) == base {
                found.push(Registers {
                    rip,
                    rsp: get64(context, RSP_AT),
                    rbp: get64(context, RBP_AT),
                    eflags: first.eflags,
                });
            }
        }
        // Only a copy was walked: nothing is written back to the thread.
        None::<()>
    })?;
    Ok(found)
}

/// Set the instruction pointer and the flags register of `thread`.
pub fn jump(thread: u32, rip: u64, eflags: u32) -> io::Result<()> {
    with_context(thread, |context| {
        put64(context, RIP_AT, rip);
        put32(context, EFLAGS_AT, eflags);
        Some(())
    })
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structures_have_the_sizes_the_system_documents() {
        assert_eq!(std::mem::size_of::<RawEvent>(), 176);
        assert_eq!(std::mem::size_of::<Context>(), 1232);
        assert_eq!(std::mem::align_of::<Context>(), 16);
    }
}
