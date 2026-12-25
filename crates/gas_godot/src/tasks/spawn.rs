use super::{place_for, standing};
use crate::report::report;
use gas_core::identity::EntityId;
use gas_core::targeting::TargetFilter;
use gas_core::world::{CancelReason, Payload, Task, TaskCx, TaskStep};
use godot::classes::PackedScene;
use godot::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

type Ready = Box<dyn Fn(&Gd<Node>)>;

/// Put a scene into the game for as long as the ability runs.
pub struct SpawnActor {
    scene: Gd<PackedScene>,
    /// Beside the avatar when none is given.
    into: Option<Gd<Node>>,
    keep: bool,
    ready: Option<Ready>,
    spawned: RefCell<Option<Gd<Node>>>,
}

impl SpawnActor {
    pub fn new(scene: Gd<PackedScene>, into: Option<Gd<Node>>) -> Self {
        Self {
            scene,
            into,
            keep: false,
            ready: None,
            spawned: RefCell::new(None),
        }
    }

    /// Leave what was spawned in the game when the ability ends.
    pub fn keeping(mut self) -> Self {
        self.keep = true;
        self
    }

    /// Told with the node once it is in the game.
    pub fn when_ready(mut self, ready: impl Fn(&Gd<Node>) + 'static) -> Self {
        self.ready = Some(Box::new(ready));
        self
    }

    /// What was spawned, while it is still there.
    pub fn spawned(&self) -> Option<Gd<Node>> {
        standing(&self.spawned.borrow())
    }
}

impl Task for SpawnActor {
    fn start(&self, cx: &mut TaskCx<'_>) -> TaskStep {
        // Nothing is made before there is a place for it: it would be nobody's.
        let Some(mut parent) = place_for(self.into.as_ref(), cx) else {
            return TaskStep::Cancelled(CancelReason::Aborted);
        };
        let Some(made) = self.scene.instantiate() else {
            return TaskStep::Cancelled(CancelReason::Aborted);
        };
        parent.add_child(&made);
        if let Some(ready) = &self.ready {
            ready(&made);
        }
        *self.spawned.borrow_mut() = Some(made);
        TaskStep::Pending
    }

    fn cancel(&self, _cx: &mut TaskCx<'_>) {
        let Some(mut made) = self.spawned.borrow_mut().take() else {
            return;
        };
        if !self.keep && made.is_instance_valid() {
            made.queue_free();
        }
    }
}

/// Wait until something enters an area, and passes the filter.
pub struct WaitOverlap {
    area: Gd<Node>,
    filter: Option<TargetFilter>,
    entered: Rc<RefCell<Option<Gd<Node>>>>,
    heard: RefCell<Vec<Callable>>,
}

const SIGNALS: [&str; 2] = ["body_entered", "area_entered"];

impl WaitOverlap {
    /// None, said in the engine's error list, unless the node is an area.
    pub fn new(area: Gd<Node>, filter: Option<TargetFilter>) -> Option<Self> {
        if !(area.is_class("Area2D") || area.is_class("Area3D")) {
            report(&["wait_overlap needs an Area2D or an Area3D"]);
            return None;
        }
        Some(Self {
            area,
            filter,
            entered: Rc::default(),
            heard: RefCell::default(),
        })
    }

    /// What entered, while it is still there.
    pub fn entered(&self) -> Option<Gd<Node>> {
        standing(&self.entered.borrow())
    }

    fn listen(&self, source: EntityId) -> Callable {
        let (entered, filter) = (Rc::clone(&self.entered), self.filter.clone());
        Callable::from_fn("wait_overlap", move |args| {
            let node = args.first().and_then(|said| said.try_to::<Gd<Node>>().ok());
            let Some(node) = node.filter(|_| entered.borrow().is_none()) else {
                return;
            };
            let admitted = match filter.as_ref() {
                None => true,
                Some(filter) => crate::targeting::accepts(Some(source), filter, &node),
            };
            if admitted {
                *entered.borrow_mut() = Some(node);
            }
        })
    }

    fn stop(&self) {
        if !self.area.is_instance_valid() {
            return;
        }
        let mut area = self.area.clone();
        for (name, callable) in SIGNALS.iter().zip(self.heard.borrow_mut().drain(..)) {
            if area.is_connected(*name, &callable) {
                area.disconnect(*name, &callable);
            }
        }
    }
}

impl Task for WaitOverlap {
    fn start(&self, cx: &mut TaskCx<'_>) -> TaskStep {
        if !self.area.is_instance_valid() {
            return TaskStep::Cancelled(CancelReason::Aborted);
        }
        let mut area = self.area.clone();
        for name in SIGNALS {
            let callable = self.listen(cx.entity());
            area.connect(name, &callable);
            self.heard.borrow_mut().push(callable);
        }
        TaskStep::Pending
    }

    fn advance(&self, _cx: &mut TaskCx<'_>, _delta: f64) -> TaskStep {
        if self.entered.borrow().is_none() {
            return TaskStep::Pending;
        }
        self.stop();
        TaskStep::Succeeded(Payload::None)
    }

    fn cancel(&self, _cx: &mut TaskCx<'_>) {
        self.stop();
    }
}
