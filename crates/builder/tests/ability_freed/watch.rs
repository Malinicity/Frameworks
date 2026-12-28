//! Grants the ability, activates it and removes it, and says what the table a
//! debugger reads holds of its instance before and after.

use gas_core::identity::AbilityHandle;
use gas_core::world::{ActivationContext, GrantOptions, RemovalPolicy};
use gas_godot::{AbilitySystemComponent, library, with_world};
use godot::classes::{INode, Node};
use godot::prelude::*;
use std::sync::atomic::Ordering;

#[derive(GodotClass)]
#[class(init, base=Node)]
struct Watch {
    frame: u32,
    granted: Option<AbilityHandle>,
    base: Base<Node>,
}

/// Say `line` in the output of the engine.
fn say(line: &str) {
    godot::global::print(&[line.to_variant()]);
}

/// Whether each instance the table holds still lives.
fn lives() -> Vec<bool> {
    let held = crate::shows::SHOWN.lives.iter();
    held.filter(|[id, _]| id.load(Ordering::Relaxed) != 0)
        .map(|[_, what]| what.load(Ordering::Relaxed) & 1 == 1)
        .collect()
}

/// The same, as `[true, false]`.
fn listed() -> String {
    let held: Vec<String> = lives().into_iter().map(|lives| lives.to_string()).collect();
    ["[", &held.join(", "), "]"].concat()
}

impl Watch {
    fn activate(&mut self) -> Option<AbilityHandle> {
        let component = self
            .base()
            .try_get_node_as::<AbilitySystemComponent>("AbilitySystemComponent")?;
        let entity = component.bind().entity()?;
        let definition = library()?.find_ability("Slash").cloned()?;
        let options = GrantOptions {
            level: 1.0,
            ..GrantOptions::default()
        };
        let handle = with_world(|world| {
            let handle = world.grant(entity, &definition, options).ok()?;
            let tried = world.try_activate(handle, ActivationContext::default());
            tried.ok().map(|_| handle)
        });
        handle.ok().flatten()
    }
}

#[godot_api]
impl INode for Watch {
    fn process(&mut self, _delta: f64) {
        self.frame += 1;
        match self.frame {
            1 => {
                // As the debugger does when it attaches.
                crate::shows::SHOWN.attached.store(1, Ordering::Relaxed);
                self.granted = self.activate();
                let granted = self.granted.is_some();
                say(&["activated ", &granted.to_string(), " ", &listed()].concat());
            }
            2 => {
                let removed = self.granted.take().is_some_and(|handle| {
                    let taken = with_world(|world| {
                        world
                            .remove_ability(handle, RemovalPolicy::default())
                            .is_ok()
                    });
                    matches!(taken, Ok(true))
                });
                say(&["removed ", &removed.to_string()].concat());
            }
            4 => {
                crate::shows::swept();
                say(&["after ", &listed()].concat());
                self.base().get_tree().quit();
            }
            _ => {}
        }
    }
}
