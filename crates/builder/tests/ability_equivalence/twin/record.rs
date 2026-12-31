//! What an entity is told, written with the names of the game, so that two
//! entities that live the same are written the same.

use gas_core::effects::EffectSpec;
use gas_core::identity::{AbilityHandle, EntityId};
use gas_core::library::Library;
use gas_core::tags::{TagId, TagNotice};
use gas_core::world::{Listener, Notice, World};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

pub type Lines = Rc<RefCell<Vec<String>>>;

pub struct Recorder {
    pub lines: Lines,
    /// The frame each line is heard in.
    pub frame: Rc<Cell<u32>>,
    pub library: Rc<Library>,
    /// The entities of this side, told apart by their place in it.
    pub roles: Rc<Vec<EntityId>>,
}

pub fn tag_name(world: &World, tag: TagId) -> String {
    match world.table().name(tag) {
        Some(name) => name.to_owned(),
        None => String::from("?"),
    }
}

fn ability_name(world: &World, handle: AbilityHandle) -> String {
    match world.ability(handle) {
        Some(held) => held.definition.name.clone(),
        None => String::from("gone"),
    }
}

impl Recorder {
    fn role(&self, who: Option<EntityId>) -> String {
        match who {
            Some(who) => match self.roles.iter().position(|held| *held == who) {
                Some(at) => at.to_string(),
                None => String::from("another"),
            },
            None => String::from("nobody"),
        }
    }

    /// An effect by its name; a cooldown has none of its own.
    fn effect(&self, spec: &EffectSpec) -> String {
        match self.library.effect_name(&spec.definition) {
            Some(name) => name.to_owned(),
            None => String::from("unnamed"),
        }
    }

    fn attribute(&self, id: gas_core::identity::AttributeId) -> String {
        let mut named = self.library.catalog().attributes();
        let found = named.find(|(_, held)| *held == id);
        match found {
            Some((name, _)) => name.to_string(),
            None => String::from("?"),
        }
    }

    fn tag(&self, world: &World, notice: &TagNotice) -> String {
        let name = |tag: &TagId| tag_name(world, *tag);
        match notice {
            TagNotice::Added(tag) => format!("tag added {}", name(tag)),
            TagNotice::Removed(tag) => format!("tag removed {}", name(tag)),
            TagNotice::CountChanged(tag, count) => format!("tag count {} {count}", name(tag)),
            TagNotice::FamilyCountChanged(tag, count) => {
                format!("family count {} {count}", name(tag))
            }
            TagNotice::FamilyPresenceChanged(tag, held) => {
                format!("family presence {} {held}", name(tag))
            }
        }
    }

    fn line(&self, world: &World, notice: &Notice) -> Option<String> {
        Some(match notice {
            Notice::AttributeChanged {
                attribute,
                old,
                new,
                ..
            } => format!("{} {old} to {new}", self.attribute(*attribute)),
            Notice::Tag(tag) => self.tag(world, tag),
            Notice::EffectAdded(_) => String::from("effect added"),
            Notice::EffectRemoved { reason, spec, .. } => {
                format!("effect removed {} {reason:?}", self.effect(spec))
            }
            Notice::EffectExecuted { spec, .. } => format!("effect executed {}", self.effect(spec)),
            Notice::Received { source, spec } => format!(
                "effect received {} from {}",
                self.effect(spec),
                self.role(*source)
            ),
            Notice::Refused(refusal) => format!("refused {refusal:?}"),
            Notice::DirectCue { phase, params, .. } => {
                let own = params.target.map(|on| world.effect_target(on));
                format!(
                    "cue {phase:?} {} on {} at {:?} facing {:?} of {} by its target {}",
                    tag_name(world, params.tag),
                    self.role(params.target),
                    params.location,
                    params.normal,
                    params.magnitude,
                    params.instigator == own
                )
            }
            Notice::Cue { phase, tag, .. } => {
                format!("effect cue {phase:?} {}", tag_name(world, *tag))
            }
            Notice::GameplayEvent(event) => format!(
                "event {} {} about {}",
                tag_name(world, event.tag),
                event.magnitude,
                self.role(event.target)
            ),
            Notice::AbilityGranted(handle) => {
                format!("granted {}", ability_name(world, *handle))
            }
            Notice::AbilityCommitted { handle, result, .. } => format!(
                "committed {} {:?}",
                ability_name(world, *handle),
                result.status
            ),
            Notice::AbilityActivated { handle, .. } => {
                format!("activated {}", ability_name(world, *handle))
            }
            Notice::ActivationFailed { handle, error } => {
                format!("failed {} {error:?}", ability_name(world, *handle))
            }
            Notice::AbilityEnded {
                handle,
                cancelled,
                reason,
                ..
            } => format!(
                "ended {} cancelled {cancelled} {reason:?}",
                ability_name(world, *handle)
            ),
            Notice::InputDecided { confirmed } => format!("decided {confirmed}"),
            Notice::TriggerCycle => String::from("trigger cycle"),
            _ => return None,
        })
    }
}

impl Listener for Recorder {
    fn notify(&self, world: &mut World, _entity: EntityId, notice: &Notice) {
        if let Some(line) = self.line(world, notice) {
            let frame = self.frame.get();
            self.lines.borrow_mut().push(format!("{frame} {line}"));
        }
    }
}
