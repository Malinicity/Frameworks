//! What may take the place of a hook of a cue: the child of its node named
//! [`HOOKS_NODE`]. A hook calls the method of its own name on that child, by
//! name, as a target is called with [`super::TARGET_METHOD`].

use super::args::CueArgs;
use super::notify::CueNotify;
use crate::report::report;
use godot::prelude::*;

/// The child of a cue's node whose methods replace the hooks of the same name.
pub const HOOKS_NODE: &str = "CueHooks";

#[derive(Clone, Copy)]
pub(super) enum Hook {
    Executed,
    PlayCue,
    OnActive,
    WhileActive,
    Removed,
}

impl Hook {
    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// The names a cue asks its child by, made once per node.
pub(super) struct Hooks {
    child: NodePath,
    executed: StringName,
    play_cue: StringName,
    on_active: StringName,
    while_active: StringName,
    on_removed: StringName,
    /// The hooks whose method is running now, one bit each.
    running: u8,
}

impl Default for Hooks {
    fn default() -> Self {
        Self {
            child: NodePath::from(HOOKS_NODE),
            executed: StringName::from("executed"),
            play_cue: StringName::from("play_cue"),
            on_active: StringName::from("on_active"),
            while_active: StringName::from("while_active"),
            on_removed: StringName::from("on_removed"),
            running: 0,
        }
    }
}

impl Hooks {
    pub(super) const fn is_running(&self, hook: Hook) -> bool {
        self.running & hook.bit() != 0
    }

    const fn name(&self, hook: Hook) -> &StringName {
        match hook {
            Hook::Executed => &self.executed,
            Hook::PlayCue => &self.play_cue,
            Hook::OnActive => &self.on_active,
            Hook::WhileActive => &self.while_active,
            Hook::Removed => &self.on_removed,
        }
    }
}

impl CueNotify {
    /// Call the method of `hook` on the child that has it, in place of the
    /// default, and say whether it was called. Nothing of this node is borrowed
    /// meanwhile, so the method may call back; the same hook asked for while it
    /// runs does the default.
    pub(super) fn delegated(&mut self, hook: Hook, params: &Gd<CueArgs>) -> bool {
        if self.hooks.is_running(hook) {
            return false;
        }
        let Some(mut child) = self.base().get_node_or_null(&self.hooks.child) else {
            return false;
        };
        if !child.has_method(self.hooks.name(hook)) {
            return false;
        }
        let name = self.hooks.name(hook).clone();
        self.hooks.running |= hook.bit();
        let called = {
            let _released = self.base_mut();
            child.try_call(&name, &[params.to_variant()])
        };
        self.hooks.running &= !hook.bit();
        if let Err(error) = called {
            report(&["GAS_Core: ", &error.to_string()]);
        }
        true
    }
}
