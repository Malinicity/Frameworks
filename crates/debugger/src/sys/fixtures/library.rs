//! A library the tests build and debug: it has lines, locals and a static of
//! its own.

use std::sync::atomic::Ordering;

mod tables {
    use std::sync::atomic::AtomicU64;

    pub static GAUGE: AtomicU64 = AtomicU64::new(5);
}

#[unsafe(no_mangle)]
pub extern "C" fn fixture_entry(p0: u64) -> u64 {
    let doubled = p0.wrapping_mul(2);
    std::hint::black_box(fixture_blocks(p0)); // calls
    doubled.wrapping_add(tables::GAUGE.load(Ordering::Relaxed)) // stops here
}

#[unsafe(no_mangle)]
pub extern "C" fn fixture_blocks(p0: u64) -> u64 {
    let doubled = std::hint::black_box(p0.wrapping_mul(2)); // nothing named yet
    let small = std::hint::black_box(doubled as u32); // one named
    let doubled = std::hint::black_box(doubled.wrapping_add(1));
    std::hint::black_box(doubled.wrapping_add(u64::from(small))) // all named
}
