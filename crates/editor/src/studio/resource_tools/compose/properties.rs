//! The properties of the chosen node: what the engine read of them, the one a value is being
//! written for, and the edit that gives it or takes it back.

use super::State;
use builder::{Inspection, Property, PropertyValue, SceneEdit, ValueKind};
use std::sync::Arc;

const UNREAD: &str = "Read the properties of the node first";
const NO_VALUE: &str = "Write a value first";
const NOT_TYPED: &str = "This property can only be reset";

/// What the panel holds about properties.
#[derive(Debug, Default)]
pub struct Properties {
    /// What the engine said of one node, with the edits staged then.
    pub read: Option<Arc<Inspection>>,
    /// The property a value is being written for.
    pub open: Option<String>,
    pub typed: String,
    /// Part of the names to show.
    pub filter: String,
}

/// What is done in the list of properties.
#[derive(Clone, Debug)]
pub enum Change {
    Open(String),
    Filter(String),
    Type(String),
    /// Give the open property what is typed.
    Submit,
    /// Give the open property a value chosen from a list.
    Give(PropertyValue),
    Reset(String),
}

fn finite(text: &str) -> Option<f64> {
    let held = text.trim().parse::<f64>().ok();
    held.filter(|held| held.is_finite())
}

/// The value `text` stands for where `kind` is taken.
pub(super) fn typed_value(kind: &ValueKind, text: &str) -> Result<PropertyValue, String> {
    let trimmed = text.trim();
    // An empty text is a value of a text.
    if trimmed.is_empty() && *kind != ValueKind::Text {
        return Err(NO_VALUE.to_owned());
    }
    match kind {
        ValueKind::Bool => trimmed
            .parse()
            .map(PropertyValue::Bool)
            .map_err(|_| String::from("Write true or false")),
        ValueKind::Int => trimmed
            .parse()
            .map(PropertyValue::Int)
            .map_err(|_| String::from("Write a whole number")),
        ValueKind::Float => finite(trimmed)
            .map(PropertyValue::Float)
            .ok_or_else(|| String::from("Write a number")),
        ValueKind::Text => Ok(PropertyValue::Text(text.to_owned())),
        ValueKind::Texts => {
            let items = trimmed.split(',').map(|item| item.trim().to_owned());
            Ok(PropertyValue::Texts(items.collect()))
        }
        ValueKind::Numbers(count) => {
            let read: Option<Vec<f64>> = trimmed.split(',').map(finite).collect();
            let read = read.filter(|held| held.len() == *count);
            read.map(PropertyValue::Numbers)
                .ok_or_else(|| ["Write ", &count.to_string(), " numbers apart by commas"].concat())
        }
        ValueKind::Packed(size) => {
            let read: Option<Vec<f64>> = trimmed.split(',').map(finite).collect();
            let read = read.filter(|held| held.len().is_multiple_of(*size));
            read.map(PropertyValue::Numbers).ok_or_else(|| {
                let size = size.to_string();
                ["Write numbers apart by commas, ", &size, " to each item"].concat()
            })
        }
        ValueKind::Resource(_) if trimmed.starts_with("res://") => {
            Ok(PropertyValue::Resource(trimmed.to_owned()))
        }
        ValueKind::Resource(_) => Err(String::from("Write a path that starts with res://")),
        ValueKind::Resources(_) => {
            let paths: Vec<&str> = trimmed.split(',').map(str::trim).collect();
            if paths.iter().all(|path| path.starts_with("res://")) {
                let paths = paths.into_iter().map(str::to_owned);
                Ok(PropertyValue::Resources(paths.collect()))
            } else {
                Err(String::from(
                    "Write paths that start with res://, apart by commas",
                ))
            }
        }
        ValueKind::Node(_) => Ok(PropertyValue::Node(trimmed.to_owned())),
        ValueKind::Nodes(_) => {
            let places = trimmed.split(',').map(|place| place.trim().to_owned());
            Ok(PropertyValue::Nodes(places.collect()))
        }
        ValueKind::Other => Err(NOT_TYPED.to_owned()),
    }
}

impl State {
    /// What was read of the chosen node.
    pub fn inspection(&self) -> Option<&Inspection> {
        let chosen = self.chosen().map(|at| self.tree.path(at))?;
        let read = self.properties.read.as_deref();
        read.filter(|held| held.node == chosen)
    }

    /// The property a value is being written for, as it was read.
    pub fn open_property(&self) -> Option<&Property> {
        let name = self.properties.open.as_deref()?;
        let mut held = self.inspection()?.properties.iter();
        held.find(|held| held.name == name)
    }

    /// The last staged edit of the property of the chosen node.
    pub fn staged_for(&self, property: &str) -> Option<&SceneEdit> {
        let chosen = self.chosen().map(|at| self.tree.path(at))?;
        self.staged.iter().rev().find(|edit| {
            matches!(
                edit,
                SceneEdit::Set { node, property: held, .. }
                | SceneEdit::Reset { node, property: held }
                    if *node == chosen && held == property
            )
        })
    }

    /// The files of the project a property that takes one of `classes` may be given, of
    /// those whose path holds what is typed. No class named is any.
    pub fn files_for(&self, classes: &[String]) -> Vec<&(String, String)> {
        let listing = self.listing.as_ref().and_then(|held| held.as_ref().ok());
        let files = listing.into_iter().flat_map(|held| held.resources.iter());
        let typed = self.properties.typed.trim();
        let takes = |class: &String| classes.is_empty() || classes.contains(class);
        files
            .filter(|(path, class)| {
                takes(class) && Some(path.as_str()) != self.scene.as_deref() && path.contains(typed)
            })
            .collect()
    }

    /// Take what was done in the list, and give the edit it asks for.
    pub(super) fn property_changed(&mut self, change: Change) -> Result<Option<SceneEdit>, String> {
        match change {
            Change::Filter(text) => self.properties.filter = text,
            Change::Type(text) => self.properties.typed = text,
            Change::Open(name) => {
                let open = self.properties.open.as_ref() != Some(&name);
                self.properties.typed.clear();
                self.properties.open = open.then_some(name);
            }
            Change::Reset(property) => {
                let node = self.inspection().ok_or(UNREAD)?.node.clone();
                return Ok(Some(SceneEdit::Reset { node, property }));
            }
            Change::Submit => {
                let open = self.open_property().ok_or(UNREAD)?;
                let value = typed_value(&open.kind, &self.properties.typed)?;
                return self.given(value);
            }
            Change::Give(value) => return self.given(value),
        }
        Ok(None)
    }

    fn given(&self, value: PropertyValue) -> Result<Option<SceneEdit>, String> {
        let property = self.open_property().ok_or(UNREAD)?.name.clone();
        let node = self.inspection().ok_or(UNREAD)?.node.clone();
        Ok(Some(SceneEdit::Set {
            node,
            property,
            value,
        }))
    }
}
