//! What a part of the script does, to each side alike and the graph side first.

use super::{HERO, Side, Twin};
use gas_core::signals::EventData;
use gas_core::world::{ActivationContext, GrantOptions, RemovalPolicy, World};
use gas_godot::{library, with_world};
use std::rc::Rc;

impl Twin {
    /// Do `work` to each side, and write what it answered in its hero's lines.
    pub(super) fn each(&mut self, what: &str, work: impl Fn(&mut World, &Side) -> String) {
        for at in 0..self.sides.len() {
            let Some(side) = self.sides.get(at) else {
                continue;
            };
            let said = match with_world(|world| work(world, side)) {
                Ok(said) => said,
                Err(_) => String::from("no world"),
            };
            side.told(HERO, format!("{} {what}: {said}", self.frame));
        }
    }

    pub(super) fn grant(&mut self, name: &'static str) {
        for side in &mut self.sides {
            let (Some(hero), Some(definition)) =
                (side.entity(HERO), side.definitions.get(name).map(Rc::clone))
            else {
                continue;
            };
            let options = GrantOptions {
                level: 1.0,
                ..GrantOptions::default()
            };
            let granted = with_world(|world| world.grant(hero, &definition, options));
            if let Ok(Ok(handle)) = granted {
                side.handles.insert(name, handle);
            }
        }
    }

    pub(super) fn activate(&mut self, name: &'static str) {
        self.each(name, |world, side| match side.handles.get(name) {
            Some(handle) => {
                let tried = world.try_activate(*handle, ActivationContext::default());
                format!("{:?}", tried.map(|_| ()))
            }
            None => String::from("not granted"),
        });
    }

    /// Activate as if an event had come from the hero about `role`.
    pub(super) fn activate_on(&mut self, name: &'static str, role: usize) {
        self.each(name, |world, side| {
            let found = side.handles.get(name).copied().zip(side.entity(role));
            let tag = world.table().find("Event.Strike");
            match found.zip(tag).zip(side.entity(HERO)) {
                Some((((handle, about), tag), hero)) => {
                    let mut event = EventData::new(tag);
                    event.instigator = Some(hero);
                    event.target = Some(about);
                    let context = ActivationContext::from_event(event);
                    format!("{:?}", world.try_activate(handle, context).map(|_| ()))
                }
                None => String::from("not granted"),
            }
        });
    }

    pub(super) fn send(&mut self, name: &'static str, role: usize) {
        self.each(name, |world, side| {
            let found = side.entity(HERO).zip(side.entity(role));
            match found.zip(world.table().find(name)) {
                Some(((hero, about), tag)) => {
                    let mut event = EventData::new(tag);
                    event.instigator = Some(hero);
                    event.target = Some(about);
                    format!("{}", world.send_event(hero, event))
                }
                None => String::from("no tag"),
            }
        });
    }

    pub(super) fn mana(&mut self, value: f64) {
        self.each("mana", |world, side| {
            let id = library().and_then(|held| held.attribute_id("Mana"));
            match id.zip(side.entity(HERO)) {
                Some((id, hero)) => format!("{}", world.set_base(hero, id, value).is_ok()),
                None => String::from("no attribute"),
            }
        });
    }

    pub(super) fn tag(&mut self, role: usize, name: &'static str, held: bool) {
        self.each(name, |world, side| {
            match side.entity(role).zip(world.table().find(name)) {
                Some((who, tag)) if held => format!("{:?}", world.add_tag(who, tag)),
                Some((who, tag)) => format!("{:?}", world.remove_tag(who, tag)),
                None => String::from("no tag"),
            }
        });
    }

    pub(super) fn effect(&mut self, name: &'static str) {
        self.each(name, |world, side| {
            let found = library().and_then(|held| held.find_effect(name).map(Rc::clone));
            match found.zip(side.entity(HERO)) {
                Some((effect, hero)) => {
                    format!("{}", world.apply(hero, Some(hero), &effect, 1.0).is_ok())
                }
                None => String::from("no effect"),
            }
        });
    }

    pub(super) fn remove(&mut self, name: &'static str) {
        self.each(name, |world, side| match side.handles.get(name) {
            Some(handle) => {
                let taken = world.remove_ability(*handle, RemovalPolicy::default());
                format!("{:?}", taken.is_ok())
            }
            None => String::from("not granted"),
        });
    }

    pub(super) fn turn(&mut self) {
        self.each("turn", |world, side| match side.entity(HERO) {
            Some(hero) => format!("{}", world.advance_turns(hero, 1)),
            None => String::from("no hero"),
        });
    }
}
