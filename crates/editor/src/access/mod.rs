//! What the editor tells assistive technology and what it accepts back.
//!
//! Iced publishes no accessibility tree. Controls declare their meaning with
//! the wrappers in `widget`, a widget operation walks the laid out interface
//! into a tree, and `platform` hands that tree to the operating system. Until
//! an assistive client asks for the tree, none of it is built.

mod bridge;
mod collect;
mod mark;
mod place;
mod platform;
mod reach;
mod widget;

pub use bridge::{Bridge, Join, Signal, focused, open, stirred};
pub use collect::{Behavior, Collect, Snapshot};
pub use mark::{Info, Mark};
pub use place::placed;
pub use reach::reachable;
pub use widget::{Button, button, check, choice, dialog, field, status};

use std::sync::atomic::{AtomicBool, Ordering};

static ACTIVE: AtomicBool = AtomicBool::new(false);

/// Whether an assistive client has asked for the tree in this process.
pub fn active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

fn activate() {
    ACTIVE.store(true, Ordering::Relaxed);
}

/// What assistive technology asks of the editor.
#[derive(Clone, Copy, Debug)]
pub enum Request {
    Activated,
    Press(accesskit::NodeId),
    Focus(accesskit::NodeId),
}
