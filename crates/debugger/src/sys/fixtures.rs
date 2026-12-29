//! Calls into the system that the program debugged by the tests makes.

use std::ffi::c_void;
use std::hint::black_box;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

type Handler = extern "system" fn(*const Raised) -> i32;

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtYieldExecution() -> i32;
    fn qsort(
        items: *mut c_void,
        count: usize,
        size: usize,
        compare: extern "C" fn(*const c_void, *const c_void) -> i32,
    );
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn AddVectoredExceptionHandler(first: u32, handler: Handler) -> *mut c_void;
    fn VirtualAlloc(at: *const c_void, size: usize, kind: u32, access: u32) -> *mut c_void;
    fn VirtualProtect(at: usize, size: usize, access: u32, old: *mut u32) -> i32;
    fn LoadLibraryW(path: *const u16) -> *mut c_void;
    fn GetProcAddress(library: *mut c_void, name: *const u8) -> *mut c_void;
    fn FreeLibrary(library: *mut c_void) -> i32;
}

/// `EXCEPTION_POINTERS`; the record begins with the code of the exception.
#[repr(C)]
struct Raised {
    record: *const u32,
    context: *mut u8,
}

/// Where a `CONTEXT` keeps the flags and the instruction pointer.
const EFLAGS_AT: usize = 0x44;
const RIP_AT: usize = 0xf8;
const TRAP_FLAG: u32 = 0x100;
/// The bytes of the read that `peek` begins with.
const PEEK_READ: u64 = 2;

/// Set for the handler to go on past a guarded read of `peek`, not make it again.
pub static PASSES_BY: AtomicBool = AtomicBool::new(false);
/// Set as well for it to go on without the trap flag, as an unwind does.
pub static UNFLAGGED: AtomicBool = AtomicBool::new(false);
/// Set for the handler to keep the thread of a guarded read until it is cleared.
pub static KEEPING: AtomicBool = AtomicBool::new(false);

const PAGE: usize = 4096;
const GUARD_VIOLATION: u32 = 0x8000_0001;
const ACCESS_VIOLATION: u32 = 0xc000_0005;

/// What the handler of the process ends it with after a fault.
pub const HANDLED: i32 = 42;
/// How many guarded reads the handler of the process answered.
pub static ARRIVED: AtomicU64 = AtomicU64::new(0);
/// What the library of the tests is to read in its static, and then answer.
pub const GAUGED: u64 = 1000;

/// The line of the call in `into_the_system`.
pub const SYSTEM_CALL: u32 = line!() + 6;

/// A call into the system's own code, which the next line follows.
#[inline(never)]
pub fn into_the_system() {
    // SAFETY: takes nothing and keeps nothing.
    let _ = unsafe { NtYieldExecution() };
    black_box(());
}

/// What the system's sort calls back, on the way to the system again.
extern "C" fn compared(_: *const c_void, _: *const c_void) -> i32 {
    into_the_system();
    0
}

/// A call that leaves this program for the system and comes back into it.
#[inline(never)]
pub fn called_back_by_the_system() {
    let mut items = [2u8, 1];
    // SAFETY: two one-byte items, and a comparison that reads neither.
    unsafe { qsort(items.as_mut_ptr().cast(), items.len(), 1, compared) };
    black_box(items);
}

/// What the handler of the process calls on a guarded read.
#[inline(never)]
pub fn answering() {
    black_box(5u64);
}

/// # Safety
/// `context` is the `CONTEXT` of what the first instruction of `peek` raised.
unsafe fn pass_by(context: *mut u8) {
    // SAFETY: both offsets are inside a `CONTEXT` and aligned for their types.
    unsafe {
        let rip = context.add(RIP_AT).cast::<u64>();
        rip.write(rip.read().wrapping_add(PEEK_READ));
        if UNFLAGGED.load(Ordering::Relaxed) {
            let flags = context.add(EFLAGS_AT).cast::<u32>();
            flags.write(flags.read() & !TRAP_FLAG);
        }
    }
}

extern "system" fn handler(raised: *const Raised) -> i32 {
    // SAFETY: the system passes pointers that live for the call, and the
    // record begins with its code.
    let code = unsafe { *(*raised).record };
    match code {
        GUARD_VIOLATION => {
            ARRIVED.fetch_add(1, Ordering::Relaxed);
            answering();
            while KEEPING.load(Ordering::Acquire) {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            if PASSES_BY.load(Ordering::Relaxed) {
                // SAFETY: only set where `peek` is what reads the guarded page.
                unsafe { pass_by((*raised).context) };
            }
            // Go on from the context: the guard is gone.
            -1
        }
        ACCESS_VIOLATION => std::process::exit(HANDLED),
        _ => 0,
    }
}

/// Answer the exceptions of this process before anything else does.
pub fn handle_exceptions() -> io::Result<()> {
    // SAFETY: the handler lives as long as the program.
    match unsafe { AddVectoredExceptionHandler(1, handler) }.is_null() {
        true => Err(io::Error::last_os_error()),
        false => Ok(()),
    }
}

/// A page of its own, to be guarded.
pub fn page() -> io::Result<usize> {
    // MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE
    // SAFETY: a new region is asked for and nothing is passed to it.
    let at = unsafe { VirtualAlloc(std::ptr::null(), PAGE, 0x3000, 0x04) };
    match at.is_null() {
        true => Err(io::Error::last_os_error()),
        false => Ok(at as usize),
    }
}

/// Make the next read of the page at `at` raise, once.
pub fn guard(at: usize) -> io::Result<()> {
    let mut old = 0;
    // PAGE_READWRITE | PAGE_GUARD
    // SAFETY: `at` is a page from `page`; `old` is a live local.
    match unsafe { VirtualProtect(at, PAGE, 0x104, &raw mut old) } {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

/// A function whose first instruction is the read, so that a trap at its entry
/// covers the instruction that raises.
#[unsafe(naked)]
pub extern "C" fn peek(_at: usize) -> u32 {
    core::arch::naked_asm!("mov eax, dword ptr [rcx]", "ret")
}

/// The lines of `reading` are counted from here: the fourth below keeps the
/// address, the fifth reads it in this very function, the sixth follows.
pub const READING: u32 = line!();
#[rustfmt::skip]
#[inline(never)]
pub fn reading(at: usize) {
    let held = black_box(at);
    // SAFETY: the address is of a page of this process that can be read.
    unsafe { core::arch::asm!("mov {seen:e}, dword ptr [{at}]", at = in(reg) held, seen = out(reg) _) };
    black_box(held);
}

/// Read address eight, which no process maps.
pub fn fault() {
    black_box(peek(black_box(8)));
}

/// Load the library at `path`, call it and unload it, twice over.
pub fn use_library(path: &Path) -> io::Result<()> {
    let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
    for _ in 0..2 {
        // SAFETY: the path ends in zero, and the library the tests build runs
        // nothing as it loads.
        let library = unsafe { LoadLibraryW(path.as_ptr()) };
        if library.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the handle is the one just opened and the name ends in zero.
        let entry = unsafe { GetProcAddress(library, c"fixture_entry".as_ptr().cast()) };
        if entry.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the function is declared so by the source it is built from.
        let entry: extern "C" fn(u64) -> u64 = unsafe { std::mem::transmute(entry) };
        if entry(7) != GAUGED + 14 {
            return Err(io::Error::other("the static was not the one written"));
        }
        // SAFETY: the handle is open, and nothing of the library is used after.
        if unsafe { FreeLibrary(library) } == 0 {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}
