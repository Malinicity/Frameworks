//! The cues the sample presents: one handled in Rust, one that is a scene.

use crate::rules::FLASH;
use gas_godot::{CueArgs, CueHandler, CueNotify, bind_cue};
use godot::classes::PackedScene;
use godot::global::Error;
use godot::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

/// Counts how many times the impact cue played.
pub struct Impact(pub Rc<Cell<u32>>);

impl CueHandler for Impact {
    fn on_execute(&self, _: &Gd<CueArgs>) {
        self.0.set(self.0.get() + 1);
    }
}

/// A cue whose presentation is a scene of the game: here a bare notifier.
pub fn bind_flash() -> bool {
    let mut notifier = CueNotify::new_alloc();
    {
        let mut set = notifier.bind_mut();
        set.auto_destroy = true;
        set.destroy_delay = 0.1;
    }
    let mut scene = PackedScene::new_gd();
    let packed = scene.pack(&notifier);
    notifier.free();
    packed == Error::OK && bind_cue(FLASH, &scene)
}
