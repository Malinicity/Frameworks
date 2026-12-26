//! The system calls of tracing. A refusal is an error that names what was
//! asked; a thread that is no longer there to ask is told apart where that is
//! an ordinary thing to meet.

use std::io;
use std::mem::MaybeUninit;
use std::ptr;

/// `error`, said to be of `operation`.
pub(super) fn named(operation: &str, error: &io::Error) -> io::Error {
    io::Error::new(error.kind(), [operation, ": ", &error.to_string()].concat())
}

fn refused(operation: &str) -> io::Error {
    named(operation, &io::Error::last_os_error())
}

fn last_was(code: i32) -> bool {
    io::Error::last_os_error().raw_os_error() == Some(code)
}

/// A request whose argument is a number.
fn request(what: libc::c_uint, thread: u32, data: usize) -> libc::c_long {
    // SAFETY: the requests made through here read their data argument as a
    // number and take no address, so no memory of this process is touched.
    unsafe {
        libc::ptrace(
            what,
            thread as libc::pid_t,
            ptr::null_mut::<libc::c_void>(),
            data as *mut libc::c_void,
        )
    }
}

/// Make the calling process a tracee of its parent; for the child of a fork,
/// before it runs another program.
pub(super) fn trace_me() -> io::Result<()> {
    if request(libc::PTRACE_TRACEME, 0, 0) == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// Have what `thread` and what it starts report what the tracer follows, and
/// die with the tracer.
pub(super) fn follow(thread: u32) -> io::Result<()> {
    let options = libc::PTRACE_O_TRACECLONE
        | libc::PTRACE_O_TRACEFORK
        | libc::PTRACE_O_TRACEVFORK
        | libc::PTRACE_O_TRACEEXEC
        | libc::PTRACE_O_TRACEEXIT
        | libc::PTRACE_O_EXITKILL;
    match request(libc::PTRACE_SETOPTIONS, thread, options as usize) {
        -1 => Err(refused("set the tracing options")),
        _ => Ok(()),
    }
}

/// Let `thread` run on, for one instruction when `one`, with `signal`
/// delivered to it. False when it is ending and cannot be asked.
pub(super) fn go(thread: u32, one: bool, signal: i32) -> io::Result<bool> {
    let (what, operation) = if one {
        (libc::PTRACE_SINGLESTEP, "step a thread")
    } else {
        (libc::PTRACE_CONT, "resume a thread")
    };
    if request(what, thread, signal as usize) != -1 {
        return Ok(true);
    }
    if last_was(libc::ESRCH) {
        return Ok(false);
    }
    Err(refused(operation))
}

/// Stop tracing the stopped `thread` and let it run.
pub(super) fn detach(thread: u32) -> io::Result<()> {
    match request(libc::PTRACE_DETACH, thread, 0) {
        -1 => Err(refused("detach a process")),
        _ => Ok(()),
    }
}

pub(super) fn registers(thread: u32) -> io::Result<libc::user_regs_struct> {
    let mut held = MaybeUninit::<libc::user_regs_struct>::uninit();
    // SAFETY: the request writes one `user_regs_struct` at its data argument,
    // which is memory of that size and alignment owned by this frame.
    let done = unsafe {
        libc::ptrace(
            libc::PTRACE_GETREGS,
            thread as libc::pid_t,
            ptr::null_mut::<libc::c_void>(),
            held.as_mut_ptr(),
        )
    };
    if done == -1 {
        return Err(refused("read the registers of a thread"));
    }
    // SAFETY: the request succeeded, so it filled the whole structure.
    Ok(unsafe { held.assume_init() })
}

pub(super) fn set_registers(thread: u32, registers: &libc::user_regs_struct) -> io::Result<()> {
    // SAFETY: the request only reads one `user_regs_struct` from its data
    // argument, which the reference keeps alive for the call.
    let done = unsafe {
        libc::ptrace(
            libc::PTRACE_SETREGS,
            thread as libc::pid_t,
            ptr::null_mut::<libc::c_void>(),
            ptr::from_ref(registers),
        )
    };
    match done {
        -1 => Err(refused("write the registers of a thread")),
        _ => Ok(()),
    }
}

/// Ask for what the ptrace event of `thread` carries, into `message`.
fn ask_message(thread: u32, message: &mut libc::c_ulong) -> libc::c_long {
    // SAFETY: the request writes one `c_ulong` at its data argument, which the
    // reference keeps alive and exclusive for the call.
    unsafe {
        libc::ptrace(
            libc::PTRACE_GETEVENTMSG,
            thread as libc::pid_t,
            ptr::null_mut::<libc::c_void>(),
            ptr::from_mut(message),
        )
    }
}

/// Whether the stopped `thread` no longer answers as stopped: only a kill can
/// take it out of its stop.
pub(super) fn is_gone(thread: u32) -> bool {
    ask_message(thread, &mut 0) == -1 && last_was(libc::ESRCH)
}

/// What the ptrace event `thread` is stopped at carries.
pub(super) fn event_message(thread: u32) -> io::Result<u64> {
    let mut message = 0;
    match ask_message(thread, &mut message) {
        -1 => Err(refused("read an event of a thread")),
        _ => Ok(message),
    }
}

/// Why a thread is stopped by a signal.
pub(super) struct Cause {
    /// The system's code for the origin of the signal.
    pub(super) code: i32,
    /// The process that sent it, when one did.
    pub(super) sender: i32,
}

/// The cause of the signal `thread` is stopped at; `None` when it is not at a
/// signal but stopped with its whole group.
pub(super) fn cause(thread: u32) -> io::Result<Option<Cause>> {
    let mut held = MaybeUninit::<libc::siginfo_t>::zeroed();
    // SAFETY: the request writes one `siginfo_t` at its data argument, which
    // is memory of that size and alignment owned by this frame.
    let done = unsafe {
        libc::ptrace(
            libc::PTRACE_GETSIGINFO,
            thread as libc::pid_t,
            ptr::null_mut::<libc::c_void>(),
            held.as_mut_ptr(),
        )
    };
    if done == -1 {
        if last_was(libc::EINVAL) {
            return Ok(None);
        }
        return Err(refused("read the signal of a thread"));
    }
    // SAFETY: the structure is plain data, zeroed above and then filled.
    let held = unsafe { held.assume_init() };
    let code = held.si_code;
    // A sender is told only for signals a process sent, whose code is not
    // positive.
    let sender = if code <= 0 {
        // SAFETY: for those signals the union holds the sender's id.
        unsafe { held.si_pid() }
    } else {
        0
    };
    Ok(Some(Cause { code, sender }))
}

/// What waiting for one thread found.
pub(super) enum Waited {
    Nothing,
    Status(i32),
    /// There is no such thread to wait for any more.
    Gone,
}

/// What `thread` reports, without blocking.
pub(super) fn wait(thread: u32) -> io::Result<Waited> {
    let mut status = 0;
    // SAFETY: the status is written to a local, and `__WALL` with a positive
    // id waits for that one thread or child only.
    let done = unsafe {
        libc::waitpid(
            thread as libc::pid_t,
            &mut status,
            libc::WNOHANG | libc::__WALL,
        )
    };
    match done {
        0 => Ok(Waited::Nothing),
        -1 if last_was(libc::EINTR) => Ok(Waited::Nothing),
        -1 if last_was(libc::ECHILD) => Ok(Waited::Gone),
        -1 => Err(refused("wait for a thread")),
        _ => Ok(Waited::Status(status)),
    }
}

/// Send `SIGSTOP` to one thread. False when it is no longer there.
pub(super) fn stop(process: u32, thread: u32) -> io::Result<bool> {
    // SAFETY: the call takes three numbers and touches no memory.
    let done = unsafe {
        libc::syscall(
            libc::SYS_tgkill,
            process as libc::pid_t,
            thread as libc::pid_t,
            libc::SIGSTOP,
        )
    };
    if done == 0 {
        return Ok(true);
    }
    if last_was(libc::ESRCH) {
        return Ok(false);
    }
    Err(refused("stop a thread"))
}

/// Send `SIGKILL` to a process this one started and has not reaped.
pub(super) fn kill(process: u32) -> io::Result<()> {
    // SAFETY: the call takes two numbers and touches no memory.
    let done = unsafe { libc::kill(process as libc::pid_t, libc::SIGKILL) };
    if done == 0 || last_was(libc::ESRCH) {
        return Ok(());
    }
    Err(refused("end the process"))
}
