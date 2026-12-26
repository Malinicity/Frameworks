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
    doubled.wrapping_add(tables::GAUGE.load(Ordering::Relaxed)) // stops here
}
