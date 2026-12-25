//! The cues the sample presents: one handled in Rust, one that is a scene.

use crate::rules::FLASH;
use gas_godot::{CueArgs, CueHandler, CueNotify, bind_cue};
use godot::classes::{Node, PackedScene};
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

/// A cue played twice in a row, so that the timer of its first playback is
/// stale when it elapses.
pub struct Timed {
    cue: Gd<CueNotify>,
    finished: Rc<Cell<u32>>,
}

impl Timed {
    /// Plays the cue under `parent`: its timer runs only inside the tree.
    pub fn play(mut parent: Gd<Node>) -> Self {
        let mut cue = CueNotify::new_alloc();
        cue.bind_mut().destroy_delay = 0.2;
        let finished = Rc::new(Cell::new(0));
        let heard = Rc::clone(&finished);
        cue.signals()
            .cue_finished()
            .connect(move |_, _| heard.set(heard.get() + 1));
        parent.add_child(&cue);
        for _ in 0..2 {
            cue.bind_mut().execute_cue(CueArgs::new_gd());
        }
        Self { cue, finished }
    }

    /// Whether the cue ended once: by the timer of its live playback alone.
    pub fn ended_once(mut self) -> bool {
        self.cue.queue_free();
        self.finished.get() == 1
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
