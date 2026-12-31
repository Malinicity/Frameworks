//! The nodes a tool adds, frees, renames and puts elsewhere: each is made on the copy as the
//! edit of a composed scene is, and refused for the same reasons.

use super::{Scene, Stop, act, one, prepare, refuse, rows};
use crate::development::tool::place;
use godot::classes::Node;
use godot::prelude::*;
use std::collections::BTreeSet;

pub(in super::super) struct Planned {
    scene: Scene,
    /// What is no longer or not yet in the scene, kept while the plan may still name it.
    apart: Vec<Gd<Node>>,
    removed: BTreeSet<i64>,
}

impl Drop for Planned {
    fn drop(&mut self) {
        for node in self.apart.drain(..) {
            if node.is_instance_valid() && node.get_parent().is_none() {
                node.free();
            }
        }
    }
}

fn node_at(given: &VarArray, index: usize) -> Result<Gd<Node>, Stop> {
    let held = given
        .get(index)
        .and_then(|held| held.try_to::<Gd<Node>>().ok());
    held.ok_or_else(|| Stop::Failed(String::from("The tool gave no node where one is needed")))
}

impl Planned {
    pub(in super::super) fn on(path: &str, root: &Gd<Node>) -> Result<Self, Stop> {
        act::admit(path)?;
        let mut scene = Scene {
            path: path.to_owned(),
            root: root.clone(),
            inherited: BTreeSet::new(),
            rows: Vec::new(),
            reset: Vec::new(),
            copies: Vec::new(),
            read: Default::default(),
        };
        prepare(&mut scene)?;
        Ok(Self {
            scene,
            apart: Vec::new(),
            removed: BTreeSet::new(),
        })
    }

    /// Where `node` is in the scene, as the changes before this one left it.
    fn at(&self, node: &Gd<Node>) -> Result<String, Stop> {
        let root = &self.scene.root;
        if node == root || root.is_ancestor_of(node) {
            Ok(place(root, node))
        } else {
            Err(refuse("missing", "node", &node.get_name().to_string()))
        }
    }

    /// Whether `node` was made apart and is still to be added.
    fn unplaced(&self, node: &Gd<Node>) -> bool {
        *node != self.scene.root
            && node.get_parent().is_none()
            && !self.removed.contains(&node.instance_id().to_i64())
    }

    fn edit(&mut self, edit: &VarArray) -> Result<(), Stop> {
        let taken = one(&mut self.scene, edit)?;
        for node in taken {
            self.removed.insert(node.instance_id().to_i64());
            self.apart.push(node);
        }
        Ok(())
    }

    fn add(&mut self, parent: &Gd<Node>, given: &VarArray) -> Result<(), Stop> {
        let child = node_at(given, 0)?;
        if !self.unplaced(&child) {
            return Err(Stop::Failed(String::from(
                "A tool adds only a node it has just made",
            )));
        }
        self.apart.push(child.clone());
        let internal = given.get(2).and_then(|held| held.try_to::<i64>().ok());
        if internal.is_some_and(|held| held != 0) {
            return Err(Stop::Failed(String::from("A tool adds no internal node")));
        }
        let at = self.at(parent)?;
        act::adopt(&mut self.scene, &at, child)
    }

    fn rename(&mut self, node: &Gd<Node>, given: &VarArray) -> Result<(), Stop> {
        let name = act::text(given, 0)?;
        if !self.unplaced(node) {
            let at = self.at(node)?;
            return self.edit(&varray!["rename", at.as_str(), name.as_str()]);
        }
        // The engine would change a name it cannot take into another one.
        let valid = GString::from(name.as_str()).validate_node_name();
        if name.is_empty() || valid != name.as_str() {
            return Err(refuse("bad_name", "name", &name));
        }
        let mut node = node.clone();
        node.set_name(name.as_str());
        self.apart.push(node);
        Ok(())
    }

    fn reparent(&mut self, node: &Gd<Node>, given: &VarArray) -> Result<(), Stop> {
        let keep = given.get(1).and_then(|held| held.try_to::<bool>().ok());
        if keep != Some(false) {
            return Err(Stop::Failed(String::from(
                "A tool keeps the place of a node relative to its parent: turn Keep Global Transform off",
            )));
        }
        let at = self.at(node)?;
        let to = self.at(&node_at(given, 0)?)?;
        self.edit(&varray!["reparent", at.as_str(), to.as_str()])
    }

    /// Make one planned call on `node`.
    pub(in super::super) fn change(
        &mut self,
        call: &str,
        node: &Gd<Node>,
        given: &VarArray,
    ) -> Result<(), Stop> {
        match call {
            "add_child" => self.add(node, given),
            "set_name" => self.rename(node, given),
            "reparent" => self.reparent(node, given),
            "queue_free" => {
                let at = self.at(node)?;
                self.edit(&varray!["remove", at.as_str()])
            }
            _ => Err(Stop::Failed(String::from(
                "The tool planned something it cannot do",
            ))),
        }
    }

    /// What is shown of the changes made.
    pub(in super::super) fn rows(&self) -> VarArray {
        rows(&self.scene)
    }
}
