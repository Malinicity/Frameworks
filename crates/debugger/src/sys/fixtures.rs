//! What the tests of the tracer need of the system: a program to debug that
//! does what only the system's own calls can do, and how its end is read.

use super::{Event, Target, elf};
use crate::Launch;
use std::ffi::CStr;
use std::hint::black_box;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// How the program is told what to do when it is the one debugged.
pub(crate) const LOADS: &str = "loads-a-library";
pub(crate) const FORKS: &str = "forks";
pub(crate) const FAULTS: &str = "faults";
pub(crate) const ABORTS: &str = "aborts";
pub(crate) const WAITS: &str = "waits";
pub(crate) const CROWD: &str = "crowd";
pub(crate) const NAMED_VALUES: &str = "keeps-named-values";
pub(crate) const USES: &str = "uses-the-library-of-the-tests";
pub(crate) const RECURSES: &str = "recurses";
pub(crate) const SORTS: &str = "sorts-through-the-c-library";
pub(crate) const SIGNALS: &str = "signals-itself";
pub(crate) const CLOCKS: &str = "reads-the-clock";
/// The calls `descend` makes of itself.
pub(crate) const DEEP: u32 = 6;
/// What the library of the tests is to read in its static, and then answer.
pub(crate) const GAUGED: u64 = 1000;
/// What the handler of the fault ends the process with.
pub(crate) const HANDLED: u32 = 42;
/// The calls of `touched` by each of the threads of a crowd.
pub(crate) const EACH: usize = 100;
pub(crate) const CALLERS: usize = 4;
pub(crate) const PATIENCE: Duration = Duration::from_secs(60);
/// A library of the C library's own that nothing loads unasked, and its one
/// function, which only answers.
const LIBRARY: &CStr = c"libBrokenLocale.so.1";
const FUNCTION: &CStr = c"__ctype_get_mb_cur_max";

#[inline(never)]
pub(crate) fn touched() {
    black_box(4u64);
}

/// The lines of `inner` are counted from here: its `let`s are the fourth to
/// the sixth below, and what it answers is on the seventh.
pub(crate) const INNER: u32 = line!();
#[rustfmt::skip]
#[inline(never)]
fn inner(p0: u64) -> u64 {
    let doubled = black_box(p0.wrapping_mul(2));
    let small = black_box(doubled as u32);
    let doubled = black_box(doubled.wrapping_add(1));
    black_box(doubled.wrapping_add(u64::from(small)))
}

#[inline(never)]
fn outer(p0: u64) -> u64 {
    let held = black_box(p0.wrapping_add(10));
    black_box(inner as fn(u64) -> u64)(held).wrapping_add(held)
}

#[inline(never)]
fn descend(depth: u32) -> u32 {
    if depth == 0 {
        touched();
        return 0;
    }
    black_box(descend(black_box(depth - 1))) + 1
}

extern "C" fn compare(_left: *const libc::c_void, _right: *const libc::c_void) -> libc::c_int {
    touched();
    0
}

/// Call `touched` from a function the C library calls back.
#[inline(never)]
fn sort() {
    let mut held = black_box([2u32, 1]);
    // SAFETY: the pointer, count and size are those of the array, and the
    // comparison reads neither element.
    unsafe {
        libc::qsort(
            held.as_mut_ptr().cast(),
            held.len(),
            size_of::<u32>(),
            Some(compare),
        );
    }
    black_box(held);
}

extern "C" fn handle_signal(_signal: libc::c_int) {
    touched();
}

/// Call `touched` from the handler of a signal.
#[inline(never)]
fn signalled() {
    handle(libc::SIGUSR1, handle_signal);
    // SAFETY: the signal has a handler that only calls a function of no effect.
    assert_eq!(unsafe { libc::raise(libc::SIGUSR1) }, 0);
}

/// How many signals the handler of `count_signals` took.
pub(crate) static ARRIVED: AtomicU64 = AtomicU64::new(0);

extern "C" fn count_signal(_signal: libc::c_int) {
    ARRIVED.fetch_add(1, Ordering::Relaxed);
}

/// Handle the signal `signal_thread` sends, and only count it.
pub(crate) fn count_signals() {
    handle(libc::SIGUSR1, count_signal);
}

/// Send one thread of the process `id`, held by its debugger, a signal that it
/// is to take when it goes on.
pub(crate) fn signal_thread(id: u32, thread: u32) -> io::Result<()> {
    let (id, thread) = (id as libc::pid_t, thread as libc::pid_t);
    // SAFETY: the call takes three numbers and touches no memory.
    match unsafe { libc::syscall(libc::SYS_tgkill, id, thread, libc::SIGUSR1) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// Set `handler` for `signal`.
pub(crate) fn handle(signal: libc::c_int, handler: extern "C" fn(libc::c_int)) {
    // SAFETY: a zeroed `sigaction` is valid, and the handlers of the tests do
    // only what a handler may.
    let installed = unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = handler as *const () as usize;
        libc::sigaction(signal, &action, std::ptr::null_mut())
    };
    assert_eq!(installed, 0);
}

#[inline(never)]
fn clocks() {
    black_box(Instant::now());
}

/// Call the library of the tests, at the path among the arguments, as it is
/// loaded twice.
fn use_library() -> io::Result<()> {
    let path = std::env::args().find(|held| held.ends_with(".so"));
    let path = std::ffi::CString::new(path.ok_or(io::ErrorKind::NotFound)?)?;
    for _ in 0..2 {
        // SAFETY: the path is a C string, and the library the tests build runs
        // nothing as it loads.
        let library = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_NOW) };
        if library.is_null() {
            return Err(io::Error::other("the library was not loaded"));
        }
        // SAFETY: the handle is the one just opened and the name a C string.
        let entry = unsafe { libc::dlsym(library, c"fixture_entry".as_ptr()) };
        if entry.is_null() {
            return Err(io::Error::other("the library lacks the function"));
        }
        // SAFETY: the function is declared so by the source it is built from.
        let entry: extern "C" fn(u64) -> u64 = unsafe { std::mem::transmute(entry) };
        assert_eq!(entry(7), GAUGED + 14);
        // SAFETY: the handle is open, and nothing of the library is used after.
        if unsafe { libc::dlclose(library) } != 0 {
            return Err(io::Error::other("the library was not unloaded"));
        }
    }
    Ok(())
}

/// This program, to be debugged and told to do `role`.
pub(crate) fn debugged(role: &str) -> io::Result<Launch> {
    let arguments = [
        "sys::fixtures::debuggee",
        "--exact",
        "--test-threads=1",
        "--skip",
        role,
    ];
    Ok(Launch {
        program: std::env::current_exe()?,
        arguments: arguments.iter().map(Into::into).collect(),
        log: PathBuf::from("/dev/null"),
        library: None,
        pause: Arc::new(AtomicBool::new(false)),
    })
}

pub(crate) fn next(target: &mut Target) -> io::Result<Event> {
    let until = Instant::now() + PATIENCE;
    while Instant::now() < until {
        if let Some(event) = target.wait(Duration::from_millis(100))? {
            return Ok(event);
        }
    }
    Err(io::Error::from(io::ErrorKind::TimedOut))
}

/// The lowest address `file` is mapped at in the process `id`.
pub(crate) fn mapped_at(id: &str, file: &Path) -> io::Result<u64> {
    let maps = std::fs::read_to_string(["/proc/", id, "/maps"].concat())?;
    let file = file.to_str().ok_or(io::ErrorKind::InvalidData)?;
    let line = maps.lines().find(|line| line.ends_with(file));
    let start = line.and_then(|line| line.split_once('-'));
    let (start, _) = start.ok_or(io::ErrorKind::NotFound)?;
    u64::from_str_radix(start, 16).map_err(io::Error::other)
}

/// Load the library, call into it and unload it.
fn load() -> io::Result<()> {
    // SAFETY: the name is a C string, and loading this library runs nothing
    // that asks for anything of the caller.
    let library = unsafe { libc::dlopen(LIBRARY.as_ptr(), libc::RTLD_NOW) };
    if library.is_null() {
        return Err(io::Error::other("the library was not loaded"));
    }
    // SAFETY: the handle is the one just opened and the name a C string.
    let function = unsafe { libc::dlsym(library, FUNCTION.as_ptr()) };
    if function.is_null() {
        return Err(io::Error::other("the library lacks the function"));
    }
    // SAFETY: the function takes nothing and returns a `size_t`.
    let function: extern "C" fn() -> libc::size_t = unsafe { std::mem::transmute(function) };
    black_box(function());
    // SAFETY: the handle is open, and nothing of the library is used after.
    match unsafe { libc::dlclose(library) } {
        0 => Ok(()),
        _ => Err(io::Error::other("the library was not unloaded")),
    }
}

/// Where the library is, and how far into it the function is.
pub(crate) fn library() -> io::Result<(PathBuf, u64)> {
    // SAFETY: as in `load`.
    let library = unsafe { libc::dlopen(LIBRARY.as_ptr(), libc::RTLD_NOW) };
    if library.is_null() {
        return Err(io::Error::other("the library was not loaded"));
    }
    let maps = std::fs::read_to_string("/proc/self/maps")?;
    // SAFETY: the handle is open and nothing of the library is used.
    unsafe { libc::dlclose(library) };
    let name = LIBRARY.to_str().map_err(io::Error::other)?;
    let mut lines = maps.lines();
    let path = lines
        .find(|line| line.ends_with(name))
        .and_then(|line| line.find('/').and_then(|at| line.get(at..)))
        .ok_or(io::ErrorKind::NotFound)?;
    let function = FUNCTION.to_str().map_err(io::Error::other)?;
    let found = elf::exported(&std::fs::read(path)?, [function]);
    let [offset] = found.ok_or(io::ErrorKind::NotFound)?;
    Ok((PathBuf::from(path), offset))
}

/// Where the system's `sched_yield` is: its library, and how far into it.
pub(crate) fn yielding() -> io::Result<(PathBuf, u64)> {
    // SAFETY: the name is a C string, looked up in what is already loaded.
    let function = unsafe { libc::dlsym(libc::RTLD_DEFAULT, c"sched_yield".as_ptr()) };
    let address = function as u64;
    let holds = |line: &&str| {
        let span = line.split(' ').next().and_then(|held| held.split_once('-'));
        let read = |held| u64::from_str_radix(held, 16).ok();
        let span = span.and_then(|(start, end)| read(start).zip(read(end)));
        span.is_some_and(|(start, end)| (start..end).contains(&address))
    };
    let maps = std::fs::read_to_string("/proc/self/maps")?;
    let line = maps.lines().find(holds);
    let path = line
        .and_then(|line| line.find('/').and_then(|at| line.get(at..)))
        .ok_or(io::ErrorKind::NotFound)?;
    let found = elf::exported(&std::fs::read(path)?, ["sched_yield"]);
    let [offset] = found.ok_or(io::ErrorKind::NotFound)?;
    Ok((PathBuf::from(path), offset))
}

/// The line of the call in `into_the_system`.
pub(crate) const SYSTEM_CALL: u32 = line!() + 6;

/// A call into the system's own code, which the next line follows.
#[inline(never)]
pub(crate) fn into_the_system() {
    // SAFETY: takes nothing and keeps nothing.
    let _ = unsafe { libc::sched_yield() };
    black_box(());
}

/// What the system's sort calls back, on the way to the system again.
extern "C" fn compared(_: *const libc::c_void, _: *const libc::c_void) -> libc::c_int {
    into_the_system();
    0
}

/// A call that leaves this program for the system and comes back into it.
#[inline(never)]
pub(crate) fn called_back_by_the_system() {
    let mut items = black_box([2u8, 1]);
    // SAFETY: two one-byte items, and a comparison that reads neither.
    unsafe { libc::qsort(items.as_mut_ptr().cast(), items.len(), 1, Some(compared)) };
    black_box(items);
}

/// Call `touched` in a new process and then here.
fn fork() {
    // SAFETY: the child calls one function that touches no lock and ends
    // without returning into the test harness.
    let child = unsafe { libc::fork() };
    if child == 0 {
        touched();
        // SAFETY: ends the new process without running anything else.
        unsafe { libc::_exit(0) };
    }
    let mut status = 0;
    // SAFETY: the status is written to a local.
    let waited = unsafe { libc::waitpid(child, &mut status, 0) };
    assert_eq!(waited, child);
    assert!(libc::WIFEXITED(status), "the new process was killed");
    assert_eq!(libc::WEXITSTATUS(status), 0);
    touched();
}

extern "C" fn handle_fault(_signal: libc::c_int) {
    // SAFETY: `_exit` may be called from a signal handler.
    unsafe { libc::_exit(HANDLED as libc::c_int) };
}

/// Read a page that cannot be read, with a handler of its own for that.
fn fault() {
    handle(libc::SIGSEGV, handle_fault);
    // SAFETY: a new anonymous mapping that nothing else refers to.
    let page = unsafe {
        libc::mmap(
            std::ptr::null_mut(),
            4096,
            libc::PROT_NONE,
            libc::MAP_PRIVATE | libc::MAP_ANONYMOUS,
            -1,
            0,
        )
    };
    assert_ne!(page, libc::MAP_FAILED);
    // SAFETY: the pointer is aligned and not null; the page refuses the read,
    // which is the fault this is here to raise.
    black_box(unsafe { std::ptr::read_volatile(page.cast::<u8>()) });
}

/// Calls of one function from several threads while others come and go.
fn crowd() {
    let call = || (0..EACH).for_each(|_| black_box(touched as fn())());
    let callers: Vec<_> = (0..CALLERS).map(|_| std::thread::spawn(call)).collect();
    for _ in 0..EACH {
        assert!(std::thread::spawn(|| black_box(())).join().is_ok());
    }
    for caller in callers {
        assert!(caller.join().is_ok());
    }
}

/// End the process `id`, which this one started, as anyone outside may.
pub(crate) fn end(id: u32) -> io::Result<()> {
    // SAFETY: the call takes two numbers and touches no memory.
    match unsafe { libc::kill(id as libc::pid_t, libc::SIGKILL) } {
        0 => Ok(()),
        _ => Err(io::Error::last_os_error()),
    }
}

/// Whether the process `id`, which this one started, was killed; it is reaped.
pub(crate) fn killed(id: u32) -> bool {
    let until = Instant::now() + PATIENCE;
    let mut status = 0;
    while Instant::now() < until {
        // SAFETY: the status is written to a local.
        let waited = unsafe { libc::waitpid(id as libc::pid_t, &mut status, libc::WNOHANG) };
        if waited != 0 {
            return waited > 0
                && libc::WIFSIGNALED(status)
                && libc::WTERMSIG(status) == libc::SIGKILL;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

/// What the debugged process does; in an ordinary run of the tests, nothing.
#[test]
fn debuggee() -> io::Result<()> {
    let told = |role| std::env::args().any(|held| held == role);
    if told(LOADS) {
        load()?;
        load()?;
    }
    if told(FORKS) {
        fork();
    }
    if told(FAULTS) {
        fault();
    }
    if told(ABORTS) {
        std::process::abort();
    }
    if told(WAITS) {
        std::thread::sleep(Duration::from_secs(3));
    }
    if told(CROWD) {
        crowd();
    }
    if told(NAMED_VALUES) {
        black_box(outer(black_box(7)));
    }
    if told(USES) {
        use_library()?;
    }
    if told(RECURSES) {
        black_box(descend(black_box(DEEP)));
    }
    if told(SORTS) {
        sort();
    }
    if told(SIGNALS) {
        signalled();
    }
    if told(CLOCKS) {
        clocks();
    }
    Ok(())
}
