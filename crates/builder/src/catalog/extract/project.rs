//! The classes a project adds to the engine, as the engine itself says them.

use super::members::Of;
use super::{Names, Reader, is, items, named};
use crate::catalog::binding;
use crate::catalog::notes::Notes;
use crate::json::Json;
use std::collections::{BTreeMap, BTreeSet};
use visual::catalog::{Availability, Catalog, Entry, Form, Owner, Unavailable};
use visual::semantic::NativeSort;

/// What was read of a project.
pub(in crate::catalog) struct Found {
    pub catalog: Catalog,
    /// The scripts the engine could not load.
    pub broken: Vec<String>,
}

/// The classes of the project `dump` describes, whose types are its own and
/// those of `engine`. `None` if it is not such a description.
pub(in crate::catalog) fn project(dump: &Json, engine: &Catalog) -> Option<Found> {
    if dump.get("frameworks")?.whole()? != 2 {
        return None;
    }
    let classes = items(dump, "classes");
    let held = engine
        .owners()
        .iter()
        .filter(|of| engine.is_class(&of.name));
    let own = classes.iter().map(|of| named(of, "name"));
    let notes = Notes::default();
    let reader = Reader {
        names: Names {
            classes: held.map(|of| &*of.name).chain(own).collect(),
            domains: engine
                .domains()
                .iter()
                .map(|of| String::from(&*of.name))
                .collect(),
            flags: BTreeSet::new(),
        },
        classes: BTreeMap::new(),
        singletons: BTreeSet::new(),
        notes: &notes,
    };
    let mut owners: Vec<Owner> = Vec::new();
    for of in classes {
        let name = named(of, "name");
        // Two scripts of one name are one class nobody can tell apart.
        if owners.iter().all(|held| &*held.name != name) {
            owners.extend(reader.scripted(of, engine));
        }
    }
    let broken = items(dump, "broken").iter().filter_map(Json::text);
    Some(Found {
        catalog: Catalog::new(engine.engine(), owners, Vec::new())?,
        broken: broken.map(String::from).collect(),
    })
}

impl Reader<'_> {
    fn scripted(&self, of: &Json, engine: &Catalog) -> Option<Owner> {
        let name = named(of, "name");
        let base = engine.owner(named(of, "inherits"))?;
        // One that extends a scripting class is one.
        if base.availability == Availability::Unavailable(Unavailable::Scripting) {
            return None;
        }
        let above = items(of, "above").iter().filter_map(Json::text);
        let lineage = above.chain([&*base.name]);
        let lineage = lineage.chain(base.lineage.iter().map(|held| &**held));
        let mut members = self.constants(name, of, "enums", "constants");
        let methods = items(of, "methods").iter();
        // What the engine calls by itself is not for others to call.
        let methods = methods.filter(|held| !is(held, "is_virtual"));
        // A static function is called on the script it is written in.
        let pathless = named(of, "path").is_empty();
        members.extend(methods.map(|held| {
            let unreachable = is(held, "is_static") && pathless;
            let unavailable = if unreachable {
                Some(Unavailable::Absent)
            } else if is(held, "is_vararg") {
                // No typed node takes any number of values of a script.
                Some(Unavailable::Untyped)
            } else {
                None
            };
            let mut entry = self.method(name, held, unavailable);
            // Nothing says that a function of a project changes nothing, save
            // for those of the runtime that only read.
            if let Form::Method { reads, output, .. } = &mut entry.form {
                *reads = output.is_some() && binding::asks(name, named(held, "name"));
            }
            if unreachable {
                entry.help =
                    "A static method of an extension class has no script to be called on.".into();
            }
            entry
        }));
        members.extend(
            items(of, "properties")
                .iter()
                .map(|held| self.loose(name, held)),
        );
        for held in items(of, "signals") {
            let method = named(held, "name");
            let (parameters, refused) = self.parameters(
                Of {
                    owner: name,
                    method,
                },
                held,
            );
            let form = Form::Signal { parameters };
            members.push(self.entry((name, method), held, refused, form));
        }
        Some(Owner {
            name: name.into(),
            sort: NativeSort::Script {
                uid: named(of, "uid").into(),
                path: named(of, "path").into(),
                engine: base.name.clone(),
            },
            holding: base.holding,
            lineage: lineage.map(Box::from).collect(),
            required: Vec::new(),
            creatable: false,
            availability: Availability::Available,
            help: named(of, "path").into(),
            members,
        })
    }

    /// A property that is read and written by its name.
    fn loose(&self, owner: &str, held: &Json) -> Entry {
        let name = named(held, "name");
        let (slot, reason) = match self.named_type(named(held, "type")) {
            Ok(slot) => (slot, None),
            Err(reason) => (super::members::ANY, Some(reason)),
        };
        let form = Form::Property {
            getter: Box::default(),
            setter: name.into(),
            index: None,
            slot,
        };
        self.entry((owner, name), held, reason, form)
    }
}

#[cfg(test)]
mod tests;
