use crate::animation::{Claim, Surface};
use crate::report::report;
use gas_core::world::{CancelReason, Payload, Task, TaskCx, TaskStep};
use godot::classes::AnimationMixer;
use godot::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// How an animation went.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AnimationOutcome {
    Completed,
    /// Another animation took the mixer.
    Interrupted,
    /// The ability ended or was cancelled first.
    Cancelled,
    BlendOut,
    /// It could not start.
    #[default]
    Failed,
}

/// How to play it.
#[derive(Clone, Debug)]
pub struct AnimationShape {
    pub rate: f64,
    pub start_time: f64,
    /// Start at the marker of this name instead of at `start_time`.
    pub section: StringName,
    /// Stop the animation when the task is cancelled.
    pub stop_on_cancel: bool,
}

impl Default for AnimationShape {
    fn default() -> Self {
        Self {
            rate: 1.0,
            start_time: 0.0,
            section: StringName::default(),
            stop_on_cancel: false,
        }
    }
}

struct Playing {
    surface: Surface,
    claim: Claim,
    heard: [Callable; 2],
}

const SIGNALS: [&str; 2] = ["animation_finished", "animation_started"];

/// Play an animation and wait for it to be over. It owns the mixer while it
/// plays: another claim takes it away and ends this one as interrupted.
pub struct PlayAnimation {
    mixer: Gd<AnimationMixer>,
    animation: StringName,
    shape: AnimationShape,
    playing: RefCell<Option<Playing>>,
    /// What the mixer's signals said, read when the task is advanced.
    said: Rc<Cell<Option<AnimationOutcome>>>,
    outcome: Cell<AnimationOutcome>,
    decided: Cell<bool>,
}

impl PlayAnimation {
    pub fn new(mixer: Gd<AnimationMixer>, animation: StringName, shape: AnimationShape) -> Self {
        Self {
            mixer,
            animation,
            shape,
            playing: RefCell::default(),
            said: Rc::default(),
            outcome: Cell::default(),
            decided: Cell::new(false),
        }
    }

    pub fn outcome(&self) -> AnimationOutcome {
        self.outcome.get()
    }

    /// End as the animation blending out, a success.
    pub fn blend_out(&self) {
        if self.said.get().is_none() {
            self.said.set(Some(AnimationOutcome::BlendOut));
        }
    }

    fn fail(&self) -> TaskStep {
        self.decide(AnimationOutcome::Failed)
    }

    fn start_seconds(&self, surface: &Surface) -> Option<f64> {
        if self.shape.section.is_empty() {
            return Some(
                self.shape
                    .start_time
                    .clamp(0.0, surface.length_of(&self.animation)),
            );
        }
        let found = surface.marker_time(&self.animation, &self.shape.section);
        if found.is_none() {
            report(&[
                "the animation has no marker called ",
                &self.shape.section.to_string(),
            ]);
        }
        found
    }

    fn listen(&self) -> [Callable; 2] {
        let name = self.animation.clone();
        let (finished, started) = (Rc::clone(&self.said), Rc::clone(&self.said));
        let ours = name.clone();
        let on_finished = Callable::from_fn("animation_finished", move |args| {
            let same = args
                .first()
                .and_then(|said| said.try_to::<StringName>().ok())
                == Some(ours.clone());
            if same && finished.get().is_none() {
                finished.set(Some(AnimationOutcome::Completed));
            }
        });
        let on_started = Callable::from_fn("animation_started", move |args| {
            let other = args
                .first()
                .and_then(|said| said.try_to::<StringName>().ok())
                .is_some_and(|said| said != name);
            if other && started.get().is_none() {
                started.set(Some(AnimationOutcome::Interrupted));
            }
        });
        [on_finished, on_started]
    }

    /// Give back what was taken. The outcome is the first one decided.
    fn finish(&self) {
        let Some(mut playing) = self.playing.borrow_mut().take() else {
            return;
        };
        if self.mixer.is_instance_valid() {
            let mut mixer = self.mixer.clone();
            for (name, callable) in SIGNALS.iter().zip(&playing.heard) {
                if mixer.is_connected(*name, callable) {
                    mixer.disconnect(*name, callable);
                }
            }
        }
        playing.claim.release();
        if self.shape.stop_on_cancel && self.outcome.get() == AnimationOutcome::Cancelled {
            playing.surface.halt();
        }
    }

    fn decide(&self, result: AnimationOutcome) -> TaskStep {
        if !self.decided.replace(true) {
            self.outcome.set(result);
        }
        self.finish();
        match self.outcome.get() {
            AnimationOutcome::Completed | AnimationOutcome::BlendOut => {
                TaskStep::Succeeded(Payload::None)
            }
            _ => TaskStep::Cancelled(CancelReason::Manual),
        }
    }
}

impl Task for PlayAnimation {
    fn start(&self, _cx: &mut TaskCx<'_>) -> TaskStep {
        let surface = Surface::of(&self.mixer);
        let Some(mut surface) = surface.filter(|held| held.can_play(&self.animation)) else {
            return self.fail();
        };
        if self.shape.rate <= 0.0 {
            report(&["an animation rate that is not above zero cannot be played"]);
            return self.fail();
        }
        let Some(from) = self.start_seconds(&surface) else {
            return self.fail();
        };
        let claim = Claim::take(&self.mixer);
        let heard = self.listen();
        let mut mixer = self.mixer.clone();
        for (name, callable) in SIGNALS.iter().zip(&heard) {
            mixer.connect(*name, callable);
        }
        surface.play(&self.animation);
        surface.shape(self.shape.rate, from);
        *self.playing.borrow_mut() = Some(Playing {
            surface,
            claim,
            heard,
        });
        TaskStep::Pending
    }

    fn advance(&self, _cx: &mut TaskCx<'_>, _delta: f64) -> TaskStep {
        if let Some(result) = self.said.get() {
            return self.decide(result);
        }
        let held = self
            .playing
            .borrow()
            .as_ref()
            .is_none_or(|playing| playing.claim.holds());
        if held {
            TaskStep::Pending
        } else {
            self.decide(AnimationOutcome::Interrupted)
        }
    }

    fn cancel(&self, _cx: &mut TaskCx<'_>) {
        if !self.decided.replace(true) {
            self.outcome.set(AnimationOutcome::Cancelled);
        }
        self.finish();
    }
}
