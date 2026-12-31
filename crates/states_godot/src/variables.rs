//! The local values of the running tree, read and written by the game.

use crate::fail;
use crate::runner::StateTreeRunner;
use gas_godot::{find_for_node, node_of, with_world};
use godot::prelude::*;
use states_core::{TreeCode, Value};

impl StateTreeRunner {
    /// The place of the variable of this name and what it starts as.
    fn declared(&self, name: &GString) -> Option<(usize, Value)> {
        let declared = self.code.map(TreeCode::variables)?;
        let name = name.to_string();
        let found = declared.iter().enumerate().find(|(_, held)| held.0 == name);
        found.map(|(at, held)| (at, held.1))
    }

    /// Whether the game is asked for the variable at this place.
    fn read_from_game(&self, at: usize) -> bool {
        let derived = self.code.map(TreeCode::derived);
        let mut read = derived.into_iter().flatten();
        read.any(|held| usize::from(held.0) == at)
    }

    fn held(&self, name: &GString) -> Option<Value> {
        let (at, start) = self.declared(name)?;
        let written = self.run.as_ref().and_then(|run| run.memory().value(at));
        Some(match written {
            Some(value) => value,
            None => start,
        })
    }

    fn write(&mut self, at: usize, value: Value) -> bool {
        let run = self.run.as_mut().filter(|_| !self.lent);
        run.is_some_and(|run| run.memory_mut().put(at, value))
    }

    /// Keep the best place a query found in the variable it names.
    pub(crate) fn keep_place(&mut self, into: u16, place: [f64; 3]) {
        if !self.write(usize::from(into), Value::Place(place)) {
            fail("STATES: a place could not be kept in its variable.");
        }
    }

    /// Whether the variable at this place names an actor.
    pub(crate) fn names_actor(&self, at: u16) -> bool {
        let declared = self.code.map(TreeCode::variables);
        let held = declared.and_then(|declared| declared.get(usize::from(at)));
        matches!(held, Some((_, Value::Actor(_))))
    }

    /// Keep the actor of the node a query chose, by its instance. With none, or
    /// one that is gone, the variable names none. Whether it names one.
    pub(crate) fn keep_actor(&mut self, into: u16, chosen: Option<i64>) -> bool {
        let node = chosen
            .and_then(InstanceId::try_from_i64)
            .and_then(|id| Gd::<Node>::try_from_instance_id(id).ok())
            .filter(|node| node.is_inside_tree() && !node.is_queued_for_deletion());
        let named = node.and_then(|node| {
            let found = {
                let _guard = self.base_mut();
                find_for_node(&node).and_then(|component| component.bind().entity())
            };
            if found.is_none() {
                fail(
                    "STATES: a query found a node of no actor, which an actor variable cannot hold.",
                );
            }
            found
        });
        // The runner's own answer, so it is written while the tree acts too.
        let run = self.run.as_mut();
        let value = Value::Actor(named);
        if !run.is_some_and(|run| run.memory_mut().put(usize::from(into), value)) {
            fail("STATES: an actor could not be kept in its variable.");
            return false;
        }
        named.is_some()
    }
}

#[godot_api(secondary)]
impl StateTreeRunner {
    /// The number a variable holds; a set flag and a named actor are one. Zero
    /// for a name the tree does not declare or a place. A value read from the game is not a
    /// number when there is nothing to read it from.
    #[func]
    pub fn number_variable(&self, name: GString) -> f64 {
        match self.declared(&name) {
            Some((at, _)) if self.read_from_game(at) => self.ask_game(at),
            _ => self.held(&name).map_or(0.0, Value::number),
        }
    }

    /// Write a flag or a number of the running tree. False for a name it does
    /// not declare, a value its kind cannot hold, or while it is acting.
    #[func]
    pub fn set_number_variable(&mut self, name: GString, value: f64) -> bool {
        let written = self
            .declared(&name)
            .filter(|(at, _)| !self.read_from_game(*at))
            .and_then(|(at, start)| Some((at, start.taking(value)?)));
        let done = written.is_some_and(|(at, value)| self.write(at, value));
        if !done {
            fail("STATES: the variable could not be written.");
        }
        done
    }

    /// Name the actor a variable holds, by any node of it; no node names none.
    /// False for a name that is no actor variable, a node of no actor, or while
    /// the tree is acting. No save keeps it: a restored run starts with none, so
    /// name it again before the next step.
    #[func]
    pub fn set_actor_variable(&mut self, name: GString, node: Option<Gd<Node>>) -> bool {
        let declared = self.declared(&name);
        let declared = declared.filter(|(_, start)| matches!(start, Value::Actor(_)));
        let named = node.map(|node| {
            let _guard = self.base_mut();
            find_for_node(&node).and_then(|component| component.bind().entity())
        });
        let done = match (declared, named) {
            // A node of no actor is not the same as no node.
            (Some(_), Some(None)) | (None, _) => false,
            (Some((at, _)), named) => self.write(at, Value::Actor(named.flatten())),
        };
        if !done {
            fail("STATES: the variable could not be written.");
        }
        done
    }

    /// The actor an actor variable names, as its body or its ability system.
    /// None when it names none, or one that is gone.
    #[func]
    pub fn actor_variable(&self, name: GString) -> Option<Gd<Node>> {
        let Some(Value::Actor(Some(id))) = self.held(&name) else {
            return None;
        };
        let actor = with_world(|world| world.effect_target(id));
        if actor.is_err() {
            fail("STATES: the game is busy and cannot be read.");
        }
        node_of(actor.ok()?)
    }

    /// The place a variable holds, the origin until one is written.
    #[func]
    pub fn place_variable(&self, name: GString) -> Vector3 {
        match self.held(&name) {
            Some(Value::Place([x, y, z])) => Vector3::new(x as f32, y as f32, z as f32),
            _ => Vector3::ZERO,
        }
    }

    /// Write a place variable of the running tree.
    #[func]
    pub fn set_place_variable(&mut self, name: GString, place: Vector3) -> bool {
        let written = self.declared(&name).and_then(|(at, start)| {
            let parts = [place.x, place.y, place.z];
            let finite = parts.iter().all(|part| part.is_finite());
            (matches!(start, Value::Place(_)) && finite)
                .then(|| (at, Value::Place(parts.map(f64::from))))
        });
        let done = written.is_some_and(|(at, value)| self.write(at, value));
        if !done {
            fail("STATES: the variable could not be written.");
        }
        done
    }
}
