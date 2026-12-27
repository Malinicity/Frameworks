//! The handwritten side of the pairs: what a careful program would write,
//! with the checks the generated code makes and nothing else.

use frameworks_game::{Fault, FaultKind};
use std::cell::Cell;

thread_local! {
    static NESTING: Cell<(u32, usize)> = const { Cell::new((0, 0)) };
}

/// `pthread_attr_t` of glibc on x86_64: 56 bytes, aligned as a `long`.
#[repr(C, align(8))]
struct Attributes {
    _opaque: [u8; 56],
}

unsafe extern "C" {
    fn pthread_self() -> usize;
    fn pthread_getattr_np(thread: usize, into: *mut Attributes) -> i32;
    fn pthread_attr_getstack(from: *const Attributes, low: *mut usize, size: *mut usize) -> i32;
    fn pthread_attr_destroy(what: *mut Attributes) -> i32;
}

/// Written from the decision alone (at most 1024 nested activations and a
/// margin of 1 MiB, or a quarter of a small stack, kept free): a program by
/// hand that honours it carries these checks too. `None` when the C library
/// cannot say what the stack of this thread is, which refuses the activation.
#[cold]
#[inline(never)]
fn stack_floor() -> Option<usize> {
    let mut attributes = Attributes { _opaque: [0; 56] };
    // SAFETY: the pointer is to a live local as large and as aligned as the
    // library's type, which the call initializes when it answers 0.
    if unsafe { pthread_getattr_np(pthread_self(), &mut attributes) } != 0 {
        return None;
    }
    let (mut low, mut size) = (0_usize, 0_usize);
    // SAFETY: the attributes were initialized above and both outputs are live
    // locals of the size of a pointer and of `size_t`.
    let read = unsafe { pthread_attr_getstack(&attributes, &mut low, &mut size) };
    // SAFETY: the attributes were initialized above and are not used again.
    unsafe { pthread_attr_destroy(&mut attributes) };
    (read == 0 && size > 0).then(|| low + (1024 * 1024).min(size / 4))
}

/// Remembers the depth and the floor it was entered with, as a careful
/// handwritten program would, so that neither its checks nor its end ask the
/// thread again.
struct Nested {
    depth: u32,
    floor: usize,
}

impl Drop for Nested {
    fn drop(&mut self) {
        NESTING.with(|cell| cell.set((self.depth, self.floor)));
    }
}

const DEPTH: u32 = 1024;
/// What the callee's frame may need of the stack.
const NEED: usize = 16 * 1024;

fn refuse(depth: u32, floor: usize, here: usize, need: usize) -> Result<(), u32> {
    if depth >= DEPTH {
        return Err(4);
    }
    if here < floor || here - floor < need {
        return Err(5);
    }
    Ok(())
}

fn nest() -> Result<Nested, u32> {
    let marker = 0_u8;
    let here = std::ptr::addr_of!(marker) as usize;
    NESTING.with(|cell| {
        let (depth, held) = cell.get();
        let floor = if held == 0 {
            stack_floor().ok_or(5_u32)?
        } else {
            held
        };
        refuse(depth, floor, here, 0)?;
        cell.set((depth + 1, floor));
        Ok(Nested { depth, floor })
    })
}

/// Whether the callee may be entered: the same two questions, and the stack
/// its frame needs, that the generated caller asks.
fn look(nested: &Nested) -> Result<(), u32> {
    let marker = 0_u8;
    let here = std::ptr::addr_of!(marker) as usize;
    refuse(nested.depth + 1, nested.floor, here, NEED)
}

fn leaf_hand(x: i64) -> Result<i64, u32> {
    x.checked_add(x).ok_or(1_u32)
}

/// A function of another crate is always a call that hands back a `Result`;
/// the handwritten side is made one too, so that both pay it.
#[inline(never)]
pub fn twice_inner(x: i64) -> Result<i64, u32> {
    let nested = nest()?;
    look(&nested)?;
    leaf_hand(x)
}

#[inline(always)]
pub fn poly_hand(a: i64, b: i64) -> Result<i64, u32> {
    let sum = a.checked_add(b).ok_or(1_u32)?;
    let gap = a.checked_sub(b).ok_or(2_u32)?;
    sum.checked_mul(gap).ok_or(3_u32)
}

#[inline(never)]
pub fn count_hand() -> Result<i64, u32> {
    let (mut total, mut counter) = (0_i64, 0_i64);
    loop {
        if counter == 1_000_000 {
            return Ok(total);
        }
        total = total.checked_add(counter).ok_or(1_u32)?;
        counter = counter.checked_add(1).ok_or(2_u32)?;
    }
}

/// The loop of the graph: the remaining count is worked out by a checked
/// subtraction, compared with zero, and the counter advances by a checked addition.
#[inline(never)]
pub fn fill_hand(n: i64) -> Result<i64, u32> {
    let mut items: Vec<i64> = Vec::new();
    let mut counter = 0_i64;
    loop {
        if n.checked_sub(counter).ok_or(1_u32)? == 0 {
            return i64::try_from(items.len()).map_err(|_| 3_u32);
        }
        items.push(counter);
        counter = counter.checked_add(1).ok_or(2_u32)?;
    }
}

fn plus(l: i64, r: i64, site: u32) -> Result<i64, Fault> {
    let overflow = Fault {
        site,
        kind: FaultKind::Overflow,
    };
    l.checked_add(r).ok_or(overflow)
}

fn minus(l: i64, r: i64, site: u32) -> Result<i64, Fault> {
    let overflow = Fault {
        site,
        kind: FaultKind::Overflow,
    };
    l.checked_sub(r).ok_or(overflow)
}

/// The same loop with the same error type as the generated code, to attribute
/// a gap. Its sites are its own.
#[inline(never)]
pub fn fill_alike(n: i64) -> Result<i64, Fault> {
    let mut items: Vec<i64> = Vec::new();
    let mut counter = 0_i64;
    loop {
        if minus(n, counter, 1)? == 0 {
            let length = Fault {
                site: 3,
                kind: FaultKind::Overflow,
            };
            return i64::try_from(items.len()).map_err(|_| length);
        }
        items.push(counter);
        counter = plus(counter, 1, 2)?;
    }
}

/// The same loop without those checks: a control that shows what they cost.
#[inline(never)]
pub fn fill_bare(n: i64) -> i64 {
    let mut items: Vec<i64> = Vec::new();
    for i in 0..n {
        items.push(i);
    }
    items.len() as i64
}
