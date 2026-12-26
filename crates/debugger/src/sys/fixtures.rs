//! Calls into the system that the program debugged by the tests makes.

use std::ffi::c_void;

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

/// The line of the call in `into_the_system`.
pub const SYSTEM_CALL: u32 = line!() + 6;

/// A call into the system's own code, which the next line follows.
#[inline(never)]
pub fn into_the_system() {
    // SAFETY: takes nothing and keeps nothing.
    let _ = unsafe { NtYieldExecution() };
    std::hint::black_box(());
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
    std::hint::black_box(items);
}
