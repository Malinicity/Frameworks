//! What the dispatch of a hook asks of the Rust allocator, with and without a
//! child that takes its place. Only the blocks of this library are counted:
//! what the engine allocates, and what a delegate of another library does, are
//! not seen. The cue has no effect sets, so a default plays nothing.

use gas_godot::{CueArgs, CueNotify, HOOKS_NODE};
use godot::prelude::*;
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicU64, Ordering};

static MADE: AtomicU64 = AtomicU64::new(0);

/// Calls made before counting, so that what is kept between calls exists.
const WARMUP: usize = 64;
const MEASURED: usize = 256;

struct Counting;

// SAFETY: every request is handed to the system allocator unchanged.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        MADE.fetch_add(1, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        unsafe { System.dealloc(pointer, layout) }
    }
    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        MADE.fetch_add(1, Ordering::Relaxed);
        unsafe { System.realloc(pointer, layout, size) }
    }
}

#[global_allocator]
static COUNTER: Counting = Counting;

/// A child that takes the place of every hook and does nothing.
#[derive(GodotClass)]
#[class(init, base=Node)]
struct CueQuiet {
    base: Base<Node>,
}

#[godot_api]
impl CueQuiet {
    #[func]
    fn executed(&self, _params: Gd<CueArgs>) {}
    #[func]
    fn play_cue(&self, _params: Gd<CueArgs>) {}
    #[func]
    fn on_active(&self, _params: Gd<CueArgs>) {}
    #[func]
    fn while_active(&self, _params: Gd<CueArgs>) {}
    #[func]
    fn on_removed(&self, _params: Gd<CueArgs>) {}
}

type Hook = fn(&mut CueNotify, Gd<CueArgs>);

const HOOKS: [(&str, Hook); 5] = [
    ("executed", CueNotify::executed),
    ("play_cue", CueNotify::play_cue),
    ("on_active", CueNotify::on_active),
    ("while_active", CueNotify::while_active),
    ("on_removed", CueNotify::on_removed),
];

/// The blocks asked for by [`MEASURED`] warmed calls.
fn counted(mut call: impl FnMut()) -> u64 {
    for _ in 0..WARMUP {
        call();
    }
    let before = MADE.load(Ordering::Relaxed);
    for _ in 0..MEASURED {
        call();
    }
    MADE.load(Ordering::Relaxed) - before
}

/// Print `ALLOC <case> <hook> <blocks>` for each hook of a cue beside `host`.
pub fn report(host: &mut Gd<Node>, say: fn(&str)) {
    for (case, delegated) in [("BARE", false), ("DELEGATED", true)] {
        let mut cue = CueNotify::new_alloc();
        if delegated {
            let mut child = CueQuiet::new_alloc();
            child.set_name(HOOKS_NODE);
            cue.add_child(&child);
        }
        host.add_child(&cue);
        let params = CueArgs::new_gd();
        for (name, hook) in HOOKS {
            let made = counted(|| hook(&mut cue.bind_mut(), params.clone()));
            say(&["ALLOC ", case, " ", name, " ", &made.to_string()].concat());
        }
        cue.queue_free();
    }
}
