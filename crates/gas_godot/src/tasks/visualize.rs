use super::{place_for, standing};
use crate::targeting::{Aimer, TargetReticle2D, TargetReticle3D};
use gas_core::signals::TargetData;
use gas_core::targeting::ProviderState;
use gas_core::world::{CancelReason, Payload, Task, TaskCx, TaskStep};
use godot::classes::PackedScene;
use godot::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

/// Show where an aim falls while it is chosen: a scene is put in the game and
/// follows the preview, and goes when the aim is confirmed or cancelled.
pub struct VisualizeTargeting {
    aimer: Rc<RefCell<Aimer>>,
    scene: Gd<PackedScene>,
    /// Beside the avatar when none is given.
    into: Option<Gd<Node>>,
    reticle: RefCell<Option<Gd<Node>>>,
    shown: RefCell<TargetData>,
}

impl VisualizeTargeting {
    pub fn new(aimer: Rc<RefCell<Aimer>>, scene: Gd<PackedScene>, into: Option<Gd<Node>>) -> Self {
        Self {
            aimer,
            scene,
            into,
            reticle: RefCell::new(None),
            shown: RefCell::default(),
        }
    }

    fn follow(&self, data: &TargetData) {
        let Some(reticle) = standing(&self.reticle.borrow()) else {
            return;
        };
        if let Ok(mut flat) = reticle.clone().try_cast::<TargetReticle2D>() {
            flat.bind_mut().follow(data);
        } else if let Ok(mut spatial) = reticle.try_cast::<TargetReticle3D>() {
            spatial.bind_mut().follow(data);
        }
    }

    fn remove(&self) {
        if let Some(mut made) = self.reticle.borrow_mut().take()
            && made.is_instance_valid()
        {
            made.queue_free();
        }
    }
}

impl Task for VisualizeTargeting {
    fn start(&self, cx: &mut TaskCx<'_>) -> TaskStep {
        // Nothing to show is not a failure of the aim, and nothing is made
        // before there is a place for it.
        let Some(mut parent) = place_for(self.into.as_ref(), cx) else {
            return TaskStep::Succeeded(Payload::None);
        };
        let Some(made) = self.scene.instantiate() else {
            return TaskStep::Succeeded(Payload::None);
        };
        parent.add_child(&made);
        *self.reticle.borrow_mut() = Some(made);
        let first = self.aimer.borrow().previewed().clone();
        self.follow(&first);
        *self.shown.borrow_mut() = first;
        TaskStep::Pending
    }

    fn advance(&self, _cx: &mut TaskCx<'_>, _delta: f64) -> TaskStep {
        let (state, previewed) = {
            let aimer = self.aimer.borrow();
            (aimer.state(), aimer.previewed().clone())
        };
        if *self.shown.borrow() != previewed {
            self.follow(&previewed);
            *self.shown.borrow_mut() = previewed;
        }
        match state {
            ProviderState::Confirmed => {
                self.remove();
                TaskStep::Succeeded(Payload::None)
            }
            ProviderState::Cancelled => {
                self.remove();
                TaskStep::Cancelled(CancelReason::Manual)
            }
            ProviderState::Idle | ProviderState::Previewing => TaskStep::Pending,
        }
    }

    fn cancel(&self, _cx: &mut TaskCx<'_>) {
        self.remove();
    }
}
