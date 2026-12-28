//! What is bound to cue tags, what is playing, and the nodes kept for reuse.

use super::args::CueArgs;
use super::notify::CueNotify;
use super::{CueHandler, TARGET_METHOD};
use crate::kept::Kept;
use gas_core::cues::{CueCatalog, CueFlags, CuePlaybacks};
use gas_core::identity::{CueHandle, EffectHandle};
use gas_core::signals::CueParams;
use gas_core::tags::TagId;
use godot::classes::PackedScene;
use godot::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

#[derive(Clone)]
pub(super) enum Presenter {
    Scene(Gd<PackedScene>),
    Handler(Rc<dyn CueHandler>),
}

pub(super) struct Binding {
    pub tag: TagId,
    pub name: StringName,
    pub presenter: Presenter,
    /// Finished cues out of the tree, ready to play again.
    pub pooled: Vec<Gd<CueNotify>>,
}

/// What plays one cue.
pub(super) struct Running {
    pub node: Option<Gd<CueNotify>>,
    pub handler: Option<Rc<dyn CueHandler>>,
    pub args: Gd<CueArgs>,
}

#[derive(Default)]
pub(super) struct Stage {
    pub catalog: CueCatalog,
    pub bindings: Vec<Binding>,
    pub playbacks: CuePlaybacks<Running>,
    pub by_cue: HashMap<CueHandle, u64>,
    pub by_effect: HashMap<(EffectHandle, usize), u64>,
    /// The tags and scene paths of the tables that are not loaded yet.
    pub declared: Option<&'static [(&'static str, &'static str)]>,
    /// The frame whose handlers were last told they are still playing.
    pub ticked: u64,
    /// Kept from one cue to the next, so that a warmed one makes nothing: the values cues
    /// are told in, the value the world is asked to fill, the handlers of a frame, the
    /// argument lists of the calls to targets and the name of the method called.
    pub args: Kept<CueArgs>,
    pub params: Option<CueParams>,
    pub due: Vec<(Rc<dyn CueHandler>, Gd<CueArgs>)>,
    pub lists: Vec<VarArray>,
    method: Option<StringName>,
}

thread_local! {
    static STAGE: RefCell<Stage> = RefCell::default();
}

/// Work on the stage. The work must not call into the engine: what it needs
/// from there it takes out first.
pub(super) fn with_stage<R>(work: impl FnOnce(&mut Stage) -> R) -> R {
    STAGE.with_borrow_mut(work)
}

/// Forget everything; the nodes kept for reuse are freed.
pub(crate) fn clear() {
    let held = STAGE.with_borrow_mut(std::mem::take);
    for binding in held.bindings {
        for cue in binding.pooled {
            if cue.is_instance_valid() {
                cue.free();
            }
        }
    }
}

impl Stage {
    /// The name of [`TARGET_METHOD`], made once.
    pub fn method(&mut self) -> StringName {
        let made = || StringName::from(TARGET_METHOD);
        self.method.get_or_insert_with(made).clone()
    }

    pub fn binding(&self, tag: TagId) -> Option<&Binding> {
        self.bindings.iter().find(|binding| binding.tag == tag)
    }

    pub fn binding_named(&self, name: &StringName) -> Option<&Binding> {
        self.bindings.iter().find(|binding| &binding.name == name)
    }

    pub fn presenter(&self, tag: TagId) -> Option<Presenter> {
        self.binding(tag).map(|binding| binding.presenter.clone())
    }

    pub fn flags(&self, tag: TagId) -> Option<CueFlags> {
        self.catalog.flags(tag)
    }

    /// Bind `tag`; what was pooled for an earlier presenter is given back.
    pub fn bind(
        &mut self,
        tag: TagId,
        name: StringName,
        presenter: Presenter,
        flags: CueFlags,
    ) -> Vec<Gd<CueNotify>> {
        self.catalog.handle(tag, flags);
        let fresh = Binding {
            tag,
            name,
            presenter,
            pooled: Vec::new(),
        };
        match self.bindings.iter_mut().find(|binding| binding.tag == tag) {
            Some(held) => {
                let same = matches!(
                    (&held.presenter, &fresh.presenter),
                    (Presenter::Scene(old), Presenter::Scene(new)) if old == new
                );
                let old = if same {
                    Vec::new()
                } else {
                    std::mem::take(&mut held.pooled)
                };
                if !same {
                    held.presenter = fresh.presenter;
                }
                old
            }
            None => {
                self.bindings.push(fresh);
                Vec::new()
            }
        }
    }

    pub fn unbind(&mut self, tag: TagId) -> Option<Vec<Gd<CueNotify>>> {
        let position = self
            .bindings
            .iter()
            .position(|binding| binding.tag == tag)?;
        self.catalog.unhandle(tag);
        Some(self.bindings.remove(position).pooled)
    }

    /// A kept cue that still exists.
    pub fn take_pooled(&mut self, tag: TagId) -> Option<Gd<CueNotify>> {
        let binding = self
            .bindings
            .iter_mut()
            .find(|binding| binding.tag == tag)?;
        while let Some(cue) = binding.pooled.pop() {
            if cue.is_instance_valid() {
                return Some(cue);
            }
        }
        None
    }

    pub fn give(&mut self, name: &StringName, cue: Gd<CueNotify>) {
        let Some(binding) = self
            .bindings
            .iter_mut()
            .find(|binding| &binding.name == name)
        else {
            return;
        };
        if !binding.pooled.contains(&cue) {
            binding.pooled.push(cue);
        }
    }
}
