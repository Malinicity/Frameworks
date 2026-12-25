//! Symbols from the library's PDB, through `dbghelp`. The safety contract
//! of the parent module applies: plain values in, owned buffers, checked
//! status out.

use super::{Handle, Registers, alone, checked, handle, wide};
use std::ffi::c_void;
use std::io;

#[repr(C)]
struct LineW {
    size: u32,
    key: *mut c_void,
    line: u32,
    file: *mut u16,
    address: u64,
}

#[repr(C)]
struct SymbolW {
    size: u32,
    type_index: u32,
    reserved: [u64; 2],
    index: u32,
    length: u32,
    module: u64,
    flags: u32,
    value: u64,
    address: u64,
    register: u32,
    scope: u32,
    tag: u32,
    name_length: u32,
    max_name: u32,
    name: [u16; NAME],
}

const NAME: usize = 256;
/// `TI_GET_LENGTH`: the size in bytes of a type.
const TYPE_LENGTH: u32 = 2;
/// `sizeof(SYMBOL_INFOW)`: the header up to and including the one-element name.
const SYMBOL_SIZE: u32 = 88;

#[repr(C)]
struct StackFrame {
    instruction: u64,
    ret: u64,
    frame: u64,
    stack: u64,
    backing: u64,
    table: u64,
    params: [u64; 4],
    reserved: [u64; 5],
    virtual_frame: i32,
    reserved2: u32,
}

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
pub(super) struct Walk {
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
    pub(super) fn at(regs: &Registers) -> Self {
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

    /// Where the frame the last step found runs.
    pub(super) const fn found(&self) -> u64 {
        self.pc.offset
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
    fn SymSetOptions(options: u32) -> u32;
    fn SymInitializeW(process: Handle, path: *const u16, invade: i32) -> i32;
    fn SymCleanup(process: Handle) -> i32;
    fn SymLoadModuleExW(
        process: Handle,
        file: Handle,
        image: *const u16,
        module: *const u16,
        base: u64,
        size: u32,
        data: *mut c_void,
        flags: u32,
    ) -> u64;
    fn SymUnloadModule64(process: Handle, base: u64) -> i32;
    fn SymGetLineFromAddrW64(
        process: Handle,
        address: u64,
        displacement: *mut u32,
        line: *mut LineW,
    ) -> i32;
    fn SymGetLineFromNameW64(
        process: Handle,
        module: *const u16,
        file: *const u16,
        line: u32,
        displacement: *mut i32,
        out: *mut LineW,
    ) -> i32;
    fn SymFromAddrW(
        process: Handle,
        address: u64,
        displacement: *mut u64,
        symbol: *mut SymbolW,
    ) -> i32;
    fn SymFromNameW(process: Handle, name: *const u16, symbol: *mut SymbolW) -> i32;
    fn SymGetTypeInfo(
        process: Handle,
        module: u64,
        type_index: u32,
        what: u32,
        out: *mut c_void,
    ) -> i32;
    fn SymSetContext(process: Handle, frame: *mut StackFrame, context: *mut c_void) -> i32;
}

/// The next frame outwards of `thread`, whose registers `context` holds; it is
/// changed as the walk goes. `false` when there is none.
pub(super) fn walk(process: usize, thread: Handle, frame: &mut Walk, context: *mut c_void) -> bool {
    let _alone = alone();
    // SAFETY: `frame` is live and of the documented size; `context` is the
    // caller's live CONTEXT; the callbacks are dbghelp's own.
    let status = unsafe {
        StackWalk64(
            AMD64,
            handle(process),
            thread,
            frame,
            context,
            std::ptr::null(),
            SymFunctionTableAccess64,
            SymGetModuleBase64,
            std::ptr::null(),
        )
    };
    status != 0 && frame.pc.offset != 0
}

/// The base of the loaded module that holds `address`, or 0.
pub fn module_of(process: usize, address: u64) -> u64 {
    let _alone = alone();
    // SAFETY: plain integers.
    unsafe { SymGetModuleBase64(handle(process), address) }
}

pub fn symbols_start(process: usize, search: &str) -> io::Result<()> {
    let _alone = alone();
    // LOAD_LINES | UNDNAME | FAIL_CRITICAL_ERRORS
    // SAFETY: plain integer.
    let _ = unsafe { SymSetOptions(0x10 | 0x2 | 0x200) };
    let path = wide(search);
    // SAFETY: `path` is a live, nul-terminated wide string.
    checked(unsafe { SymInitializeW(handle(process), path.as_ptr(), 0) })
}

/// Forget what was loaded for `process`. A process started later may be given
/// the same handle and load its library at the same address.
pub fn symbols_stop(process: usize) {
    let _alone = alone();
    // SAFETY: plain integer; nothing read through it is kept.
    let _ = unsafe { SymCleanup(handle(process)) };
}

pub fn symbols_load(process: usize, file: usize, base: u64) -> io::Result<()> {
    let _alone = alone();
    // SAFETY: null names are allowed; `file` is the image handle of the event.
    let loaded = unsafe {
        SymLoadModuleExW(
            handle(process),
            handle(file),
            std::ptr::null(),
            std::ptr::null(),
            base,
            0,
            std::ptr::null_mut(),
            0,
        )
    };
    match loaded {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

pub fn symbols_unload(process: usize, base: u64) -> io::Result<()> {
    let _alone = alone();
    // SAFETY: plain integers.
    checked(unsafe { SymUnloadModule64(handle(process), base) })
}

fn blank_line() -> LineW {
    LineW {
        size: std::mem::size_of::<LineW>() as u32,
        key: std::ptr::null_mut(),
        line: 0,
        file: std::ptr::null_mut(),
        address: 0,
    }
}

fn wide_at(pointer: *const u16) -> String {
    let mut units = Vec::new();
    for index in 0..1024 {
        // SAFETY: `pointer` came from dbghelp, which returns a nul-terminated
        // string it owns; reading stops at the nul and at a hard bound.
        let unit = unsafe { *pointer.add(index) };
        if unit == 0 {
            break;
        }
        units.push(unit);
    }
    String::from_utf16_lossy(&units)
}

/// The source line the code at `address` belongs to.
pub fn line_at(process: usize, address: u64) -> Option<(String, u32)> {
    let _alone = alone();
    let mut line = blank_line();
    let mut displacement = 0u32;
    // SAFETY: `line` and `displacement` are live and correctly sized.
    let status = unsafe {
        SymGetLineFromAddrW64(
            handle(process),
            address,
            &raw mut displacement,
            &raw mut line,
        )
    };
    (status != 0 && !line.file.is_null()).then(|| (wide_at(line.file), line.line))
}

/// The address of the first code on `file`:`line`, or of the next line that
/// has code, with the line it is on.
pub fn address_of(process: usize, file: &str, line: u32) -> Option<(u64, u32)> {
    let _alone = alone();
    let name = wide(file);
    let mut found = blank_line();
    let mut displacement = 0i32;
    // SAFETY: the strings are live and nul-terminated; the outputs are live.
    let status = unsafe {
        SymGetLineFromNameW64(
            handle(process),
            std::ptr::null(),
            name.as_ptr(),
            line,
            &raw mut displacement,
            &raw mut found,
        )
    };
    (status != 0).then_some((found.address, found.line))
}

fn blank_symbol() -> SymbolW {
    SymbolW {
        size: SYMBOL_SIZE,
        type_index: 0,
        reserved: [0; 2],
        index: 0,
        length: 0,
        module: 0,
        flags: 0,
        value: 0,
        address: 0,
        register: 0,
        scope: 0,
        tag: 0,
        name_length: 0,
        max_name: (NAME - 1) as u32,
        name: [0; NAME],
    }
}

/// Where the variable or function called `name` is, once its library is loaded.
pub fn symbol_address(process: usize, name: &str) -> Option<u64> {
    let _alone = alone();
    let wanted = wide(name);
    let mut symbol = blank_symbol();
    // SAFETY: `wanted` is nul-terminated; `symbol` has room for its name.
    let status = unsafe { SymFromNameW(handle(process), wanted.as_ptr(), &raw mut symbol) };
    (status != 0 && symbol.address != 0).then_some(symbol.address)
}

/// The name of the function that holds `address`.
pub fn function_at(process: usize, address: u64) -> Option<String> {
    let _alone = alone();
    let mut symbol = blank_symbol();
    let mut displacement = 0u64;
    // SAFETY: `symbol` has room for the name its `max_name` allows.
    let status = unsafe {
        SymFromAddrW(
            handle(process),
            address,
            &raw mut displacement,
            &raw mut symbol,
        )
    };
    if status == 0 {
        return None;
    }
    // A name cut short ends in a zero before the length that is told.
    let length = usize::try_from(symbol.name_length).ok()?;
    let name = symbol.name.iter().take(length).copied();
    let name: Vec<u16> = name.take_while(|unit| *unit != 0).collect();
    Some(String::from_utf16_lossy(&name))
}

/// Where a local or parameter of the frame at `rip`/`rsp`/`rbp` is kept:
/// the CodeView register it is relative to and the offset from it. Only an
/// value of the module at `base` that is `size` bytes long is answered.
pub fn local(
    process: usize,
    regs: &Registers,
    base: u64,
    (name, size): (&str, u64),
) -> Option<(u32, i64)> {
    // The frame set as context must still be it when the name is looked up.
    let _alone = alone();
    let mut frame = StackFrame {
        instruction: regs.rip,
        ret: 0,
        frame: regs.rbp,
        stack: regs.rsp,
        backing: 0,
        table: 0,
        params: [0; 4],
        reserved: [0; 5],
        virtual_frame: 0,
        reserved2: 0,
    };
    // SAFETY: `frame` is live and correctly sized; no extra context is given.
    let set = unsafe { SymSetContext(handle(process), &raw mut frame, std::ptr::null_mut()) };
    // dbghelp answers FALSE with no error when this frame is already the
    // context: a second reading of the same stop.
    if set == 0 && std::io::Error::last_os_error().raw_os_error() != Some(0) {
        return None;
    }
    let wanted = wide(name);
    let mut symbol = blank_symbol();
    // SAFETY: `wanted` is nul-terminated; `symbol` has room for its name.
    let status = unsafe { SymFromNameW(handle(process), wanted.as_ptr(), &raw mut symbol) };
    // Register-relative (0x10) symbols are the ones a debug build keeps.
    let held = status != 0 && symbol.flags & 0x10 != 0 && symbol.module == base;
    (held && type_length(process, &symbol) == Some(size))
        .then_some((symbol.register, symbol.address as i64))
}

/// The size of the type a symbol is declared with. The size field of a
/// frame's symbol does not say it.
fn type_length(process: usize, symbol: &SymbolW) -> Option<u64> {
    let mut length = 0u64;
    // SAFETY: `TI_GET_LENGTH` writes one 64-bit value into `length`.
    let status = unsafe {
        SymGetTypeInfo(
            handle(process),
            symbol.module,
            symbol.type_index,
            TYPE_LENGTH,
            (&raw mut length).cast(),
        )
    };
    (status != 0).then_some(length)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn structures_have_the_sizes_the_system_documents() {
        assert_eq!(std::mem::size_of::<LineW>(), 40);
        assert_eq!(std::mem::size_of::<StackFrame>(), 128);
        assert_eq!(std::mem::size_of::<Walk>(), 264);
        assert_eq!(std::mem::offset_of!(SymbolW, name), 84);
    }

    /// A process started later can be given the handle of one that ended, and
    /// its library is mapped at the same address.
    #[test]
    fn a_handle_used_again_loads_the_library_as_the_first_time() -> io::Result<()> {
        use std::os::windows::io::AsRawHandle;
        let mut child = std::process::Command::new("cmd.exe")
            .args(["/d", "/c", "pause"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()?;
        let process = child.as_raw_handle() as usize;
        let image = std::fs::File::open(std::env::current_exe()?)?;
        let file = image.as_raw_handle() as usize;
        let session = || {
            symbols_start(process, "")?;
            symbols_load(process, file, 0x7000_0000)
        };
        let first = session();
        symbols_stop(process);
        let second = session();
        symbols_stop(process);
        drop(child.stdin.take());
        child.wait()?;
        first?;
        second
    }
}
